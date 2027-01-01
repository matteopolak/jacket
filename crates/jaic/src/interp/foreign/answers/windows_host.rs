//! A Windows host answering compile-time code of a POSIX target: the calls `reach::HostCall`
//! names, in the target's numbers and records. `errno` is a cell of the program's own, which
//! only these calls set: the calls Windows makes natively report failure by their results.
// Calls the Windows memory, random and C runtime functions.
#![allow(unsafe_code)]
use std::fs::File;
use std::io::{IsTerminal, Seek, SeekFrom};
use std::os::windows::fs::FileExt;

use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, VirtualAlloc, VirtualFree, VirtualProtect,
};

use crate::interp::clock::host::HostClock;
use crate::interp::clock::{self, TM_SIZE, TimeCall};
use crate::interp::errno::Errno;
use crate::interp::files::Fd;
use crate::interp::files::calls::{self, FileCall};
use crate::interp::files::host_files::{HostLibrary, HostWorld};
use crate::interp::foreign::reach::HostCall;
use crate::interp::globals::ZeroedBlock;
use crate::interp::mapping::{self, MapCall, Mappings, Request};
use crate::interp::posix::PosixAbi;
use crate::interp::processors;
use crate::interp::rets::Rets;
use crate::interp::sandbox::guest::{self, read_u8, write_uint};
use crate::interp::thread_calls::SyncCall;
use crate::interp::{Interp, Res};
use crate::ir::{ForeignId, Program};

/// What this host does for one procedure of a POSIX library.
#[derive(Clone, Copy, Default)]
pub(in crate::interp) struct Answered {
    /// Answered by the thread scheduler, which may have to block.
    sync: Option<SyncCall>,
    host: Option<HostCall>,
    time: Option<TimeCall>,
    file: Option<FileCall>,
    mapping: Option<MapCall>,
}

impl Answered {
    pub(in crate::interp) fn from_name(symbol: &str) -> Option<Answered> {
        let name = symbol.strip_suffix("$INODE64").unwrap_or(symbol);

        Some(Answered {
            sync: SyncCall::from_name(name),
            host: HostCall::from_name(name),
            time: TimeCall::from_name(name),
            file: FileCall::from_name(name),
            mapping: MapCall::from_name(name).filter(|call| call.on_windows()),
        })
    }
}

#[derive(Default)]
pub(in crate::interp) struct HostState {
    /// The program's `errno`; made when it is first set or asked for.
    errno: Option<ZeroedBlock>,
    /// `mach_task_self_`.
    task: Option<ZeroedBlock>,
    /// The record `gmtime` and `localtime` hand out, made on first use.
    calendar: Option<ZeroedBlock>,
    /// The mappings `mmap` made, with their lengths, so `munmap` releases whole ones.
    mapped: Vec<(u64, u64)>,
    /// The shared, writable mappings of files, whose bytes `msync` and `munmap` write back.
    shared: Vec<SharedMapping>,
    /// The program's open files, streams and folders.
    files: HostLibrary,
}

struct SharedMapping {
    address: u64,
    length: u64,
    file: File,
    offset: u64,
}

impl SharedMapping {
    /// Write the mapped bytes back, as far as the file reaches.
    fn write_back(&self) -> std::io::Result<()> {
        let length = self
            .length
            .min(self.file.metadata()?.len().saturating_sub(self.offset));
        // SAFETY: the mapping's own bytes, readable while the program may write them.
        let bytes =
            unsafe { std::slice::from_raw_parts(self.address as *const u8, length as usize) };
        let mut done = 0;

        while done < bytes.len() {
            done += self
                .file
                .seek_write(&bytes[done..], self.offset + done as u64)?;
        }

        Ok(())
    }
}

unsafe extern "C" {
    fn _putenv_s(name: *const u8, value: *const u8) -> i32;
}

/// The zero-terminated string at `addr`, with its terminator.
fn c_string(addr: u64) -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..u64::MAX)
        .map(|i| {
            if addr == 0 {
                0
            } else {
                read_u8(addr + i)
            }
        })
        .take_while(|&byte| byte != 0)
        .collect();

    bytes.push(0);
    bytes
}

fn protection(prot: u64) -> u32 {
    match (prot & 4 != 0, prot & 2 != 0, prot & 1 != 0) {
        (true, true, _) => PAGE_EXECUTE_READWRITE,
        (true, false, _) => PAGE_EXECUTE_READ,
        (false, true, _) => PAGE_READWRITE,
        (false, false, true) => PAGE_READONLY,
        (false, false, false) => PAGE_NOACCESS,
    }
}

impl HostState {
    fn errno_address(
        &mut self,
        interp_window: Option<&std::sync::Arc<crate::interp::Window>>,
    ) -> Option<u64> {
        if self.errno.is_none() {
            self.errno = Some(ZeroedBlock::in_window(interp_window, 4, 4)?);
        }

        self.errno.as_ref().map(ZeroedBlock::addr)
    }

    /// Set the program's `errno` to Linux's `code` in its numbers; returns -1.
    fn fail(
        &mut self,
        abi: PosixAbi,
        window: Option<&std::sync::Arc<crate::interp::Window>>,
        code: Errno,
    ) -> Option<u64> {
        let cell = self.errno_address(window)?;

        write_uint(cell, 4, u64::from(abi.errno(code).0));
        Some(u64::MAX)
    }

    /// Anonymous memory or a copy of a file's bytes, anywhere the system chooses; 0 when
    /// there is no room.
    fn map(&mut self, abi: PosixAbi, request: Request) -> Option<u64> {
        let Request {
            length,
            protection: prot,
            flags,
            descriptor,
            offset,
            ..
        } = request;
        let anonymous = if abi.darwin() {
            0x1000
        } else {
            0x20
        };

        const FIXED: u64 = 0x10;
        const SHARED: u64 = 0x01;

        if flags & FIXED != 0 {
            return None;
        }

        if flags & anonymous == 0 {
            let shared = flags & SHARED != 0 && prot & 2 != 0;

            return self.map_file(length, prot, shared, descriptor, offset);
        }

        // Pages nobody may touch are only reserved; `mprotect` commits them.
        let kind = if prot == 0 {
            MEM_RESERVE
        } else {
            MEM_RESERVE | MEM_COMMIT
        };
        // SAFETY: a new allocation at an address of the system's choosing.
        let at = unsafe { VirtualAlloc(std::ptr::null(), length as usize, kind, protection(prot)) }
            as u64;

        if at != 0 {
            self.mapped.push((at, length));
        }

        Some(at)
    }

    /// New pages holding the bytes of `descriptor` from `offset`, zeros past the file's end.
    fn map_file(
        &mut self,
        length: u64,
        prot: u64,
        shared: bool,
        descriptor: u64,
        offset: u64,
    ) -> Option<u64> {
        let mut file = self
            .files
            .files
            .file(Fd(descriptor as i32))?
            .try_clone()
            .ok()?;
        // SAFETY: a new allocation at an address of the system's choosing.
        let at = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                length as usize,
                MEM_RESERVE | MEM_COMMIT,
                PAGE_READWRITE,
            )
        } as u64;

        if at == 0 {
            return Some(0);
        }

        // SAFETY: the pages just committed.
        let bytes = unsafe { std::slice::from_raw_parts_mut(at as *mut u8, length as usize) };
        // Positioned reads move the file's cursor on Windows.
        let position = file.stream_position().ok()?;
        let mut done = 0;

        while done < bytes.len() {
            match file.seek_read(&mut bytes[done..], offset + done as u64) {
                Ok(0) => break,
                Ok(got) => done += got,
                Err(_) => return None,
            }
        }

        file.seek(SeekFrom::Start(position)).ok()?;
        self.mapped.push((at, length));

        let mut old = 0;

        // SAFETY: changes the protection of the pages just committed.
        if unsafe {
            VirtualProtect(
                at as *const _,
                length as usize,
                protection(prot),
                &raw mut old,
            )
        } == 0
        {
            return None;
        }

        if shared {
            self.shared.push(SharedMapping {
                address: at,
                length,
                file,
                offset,
            });
        }

        Some(at)
    }

    /// Write back the shared mappings that overlap `length` bytes at `address`.
    fn sync(&self, address: u64, length: u64) -> std::io::Result<()> {
        self.shared
            .iter()
            .filter(|m| m.address < address + length && address < m.address + m.length)
            .try_for_each(SharedMapping::write_back)
    }

    fn unmap(&mut self, address: u64, length: u64) -> bool {
        if self.sync(address, length).is_err() {
            return false;
        }

        self.shared
            .retain(|m| m.address < address || address + length < m.address + m.length);

        let Some(index) = self.mapped.iter().position(|&(base, size)| {
            base <= address && address + length <= base + size.next_multiple_of(4096)
        }) else {
            return false;
        };
        let (base, size) = self.mapped[index];

        if address == base && length >= size {
            self.mapped.swap_remove(index);
            // SAFETY: releases an allocation `map` made, which the program gave back.
            return unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) } != 0;
        }

        // SAFETY: the range lies inside an allocation `map` made.
        unsafe { VirtualFree(address as *mut _, length as usize, MEM_DECOMMIT) != 0 }
    }

    /// `None` when there is no answer for these arguments.
    fn answer(
        &mut self,
        abi: PosixAbi,
        window: Option<&std::sync::Arc<crate::interp::Window>>,
        call: HostCall,
        args: &[u64],
    ) -> Option<u64> {
        let arg = |i: usize| args.get(i).copied().unwrap_or(0);

        Some(match call {
            HostCall::Errno => self.errno_address(window)?,
            HostCall::IsTerminal => u64::from(match arg(0) as i32 {
                0 => std::io::stdin().is_terminal(),
                1 => std::io::stdout().is_terminal(),
                2 => std::io::stderr().is_terminal(),
                _ => false,
            }),
            HostCall::ProcessId => u64::from(std::process::id()),
            // The settings that describe the machine; the limits of a POSIX system have no
            // counterpart here.
            HostCall::SystemSetting => match abi.sysconf_label(arg(0) as i32) {
                // Every CPU Windows runs on has pages of this size.
                Some("PAGESIZE") => 4096,
                Some("NPROCESSORS_CONF" | "NPROCESSORS_ONLN") => processors::count(),
                _ => return self.fail(abi, window, Errno::INVAL),
            },
            HostCall::ProcessorSetting => match processors::sysctl(args)? {
                Ok(()) => 0,
                Err(code) => return self.fail(abi, window, code),
            },
            HostCall::SetVariable | HostCall::UnsetVariable => {
                let name = c_string(arg(0));
                // The program names the variable: it is not one of jacket's own.
                #[allow(clippy::disallowed_methods)]
                let value = if call == HostCall::SetVariable {
                    // An existing variable stays unless the caller asks to overwrite it.
                    let existing = std::str::from_utf8(&name[..name.len() - 1])
                        .is_ok_and(|name| std::env::var_os(name).is_some());

                    if arg(2) as u32 == 0 && existing {
                        return Some(0);
                    }

                    c_string(arg(1))
                } else {
                    vec![0]
                };

                // SAFETY: two zero-terminated strings.
                if unsafe { _putenv_s(name.as_ptr(), value.as_ptr()) } != 0 {
                    return self.fail(abi, window, Errno::INVAL);
                }

                0
            }
            // `getentropy` gives at most 256 bytes a call.
            HostCall::Entropy => {
                let length = arg(1) as usize;
                let mut bytes = [0u8; 256];
                // SAFETY: fills the first `length` bytes of the buffer above.
                let filled = length <= bytes.len()
                    && unsafe {
                        BCryptGenRandom(
                            std::ptr::null_mut(),
                            bytes.as_mut_ptr(),
                            length as u32,
                            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                        )
                    } >= 0;

                if !filled {
                    return self.fail(abi, window, Errno::INVAL);
                }

                for (i, &byte) in bytes[..length].iter().enumerate() {
                    write_uint(arg(0) + i as u64, 1, u64::from(byte));
                }

                0
            }
        })
    }
}

/// This machine's mappings, made with `VirtualAlloc`, for one call of a program of `abi`.
struct WindowsMappings<'a> {
    host: &'a mut HostState,
    abi: PosixAbi,
    window: Option<&'a std::sync::Arc<crate::interp::Window>>,
}

impl Mappings for WindowsMappings<'_> {
    type Error = Errno;

    fn number(&self, error: Errno) -> u64 {
        u64::from(self.abi.errno(error).0)
    }

    fn fail(&mut self, error: Errno) -> u64 {
        // -1 whether or not the program has room for its `errno`.
        self.host
            .fail(self.abi, self.window, error)
            .unwrap_or(u64::MAX)
    }

    fn map(&mut self, request: Request) -> Option<Result<u64, Errno>> {
        if request.length == 0 {
            return Some(Err(Errno::INVAL));
        }

        Some(match self.host.map(self.abi, request)? {
            0 => Err(Errno::NOMEM),
            at => Ok(at),
        })
    }

    fn unmap(&mut self, address: u64, length: u64) -> Option<Result<(), Errno>> {
        Some(if self.host.unmap(address, length) {
            Ok(())
        } else {
            Err(Errno::INVAL)
        })
    }

    fn protect(&mut self, address: u64, length: u64, prot: u64) -> Option<Result<(), Errno>> {
        let (address, length) = (address as *mut _, length as usize);
        let mut old = 0;
        // SAFETY: both calls only change pages of the program's own address range, and fail
        // for a range that is not allocated.
        let done = unsafe {
            if prot == 0 {
                VirtualProtect(address, length, PAGE_NOACCESS, &raw mut old) != 0
            } else {
                !VirtualAlloc(address, length, MEM_COMMIT, protection(prot)).is_null()
                    && VirtualProtect(address, length, protection(prot), &raw mut old) != 0
            }
        };

        Some(if done {
            Ok(())
        } else {
            Err(Errno::NOMEM)
        })
    }

    fn sync(&mut self, address: u64, length: u64, _: u64) -> Option<Result<(), Errno>> {
        Some(self.host.sync(address, length).map_err(|_| Errno::INVAL))
    }

    /// Not offered: `MapCall::on_windows` leaves these out.
    fn advise(&mut self, _: u64, _: u64, _: u64, _: bool) -> Option<Result<(), Errno>> {
        None
    }

    fn lock(&mut self, _: u64, _: u64, _: bool) -> Option<Result<(), Errno>> {
        None
    }
}

impl Interp {
    /// The storage of a variable of the program's C library: `mach_task_self_`, which only the
    /// answered Mach calls receive.
    pub(in crate::interp::foreign) fn library_data(&mut self, symbol: &str) -> Option<u64> {
        if symbol != "mach_task_self_" {
            return None;
        }

        let window = self.window.clone();
        let host = &mut self.foreign_host;

        if host.task.is_none() {
            host.task = Some(ZeroedBlock::in_window(window.as_ref(), 4, 4)?);
        }

        host.task.as_ref().map(ZeroedBlock::addr)
    }

    /// Set the program's `errno` to Linux's error `code`, in the numbers of `target`.
    pub(in crate::interp) fn set_program_errno(&mut self, target: PosixAbi, code: Errno) {
        let window = self.window.clone();

        guest::with_memory(self.memory, self.addresses, self.layout, || {
            self.foreign_host.fail(target, window.as_ref(), code);
        });
    }

    /// Answer compile-time code's call of `id`, or refuse it when there is no answer for these
    /// arguments.
    #[cold]
    pub(in crate::interp::foreign) fn answer_library_call(
        &mut self,
        program: &Program,
        id: ForeignId,
        args: &[u64],
    ) -> Res<Rets> {
        let answered = self.foreign_target(id).answered.unwrap_or_default();
        let abi = program
            .target_os
            .zip(program.target_cpu)
            .and_then(|(os, cpu)| PosixAbi::of(os, cpu));

        // Answered by the thread scheduler, which may have to block.
        if let (Some(abi), Some(fun)) = (abi, answered.sync)
            && let Some(value) = self.posix_sync(abi, fun, args)?
        {
            return Ok(Rets::from(vec![value]));
        }

        let window = self.window.clone();
        let answer = abi.and_then(|abi| {
            crate::progress::before_foreign_call();
            guest::with_memory(self.memory, self.addresses, self.layout, || {
                let host = &mut self.foreign_host;

                if let Some(call) = answered.host {
                    return host.answer(abi, window.as_ref(), call, args);
                }

                if let Some(call) = answered.mapping {
                    let mut mappings = WindowsMappings {
                        host,
                        abi,
                        window: window.as_ref(),
                    };

                    return mapping::answer(&mut mappings, call, args);
                }

                if let Some(call) = answered.time {
                    let calendar = &mut host.calendar;
                    let shared = || {
                        if calendar.is_none() {
                            let block = ZeroedBlock::in_window(window.as_ref(), TM_SIZE, 8)?;

                            *calendar = Some(block);
                        }

                        calendar.as_ref().map(ZeroedBlock::addr)
                    };

                    return match clock::answer(&mut HostClock, abi, shared, call, args)? {
                        Ok(value) => Some(value),
                        Err(failed) => {
                            host.fail(abi, window.as_ref(), failed.errno)?;
                            Some(failed.returns)
                        }
                    };
                }

                let call = answered.file?;
                let mut world = HostWorld::new(&mut host.files, abi, window.as_ref());

                match calls::answer(&mut world, call, args)? {
                    Ok(value) => Some(value),
                    Err(failed) => {
                        host.fail(abi, window.as_ref(), failed.errno)?;
                        Some(failed.returns)
                    }
                }
            })
        });

        match answer {
            Some(value) => Ok(Rets::from(vec![value])),
            None => self
                .foreign_c_library_trap(program, id)
                .map(|_| Rets::from(vec![])),
        }
    }

    /// The calls a Windows host makes natively do not set the program's `errno`.
    pub(in crate::interp::foreign) fn hand_errno_to_host(&mut self, _program: &Program) {
    }

    pub(in crate::interp::foreign) fn take_errno_from_host(&mut self, _program: &Program) {
    }
}
