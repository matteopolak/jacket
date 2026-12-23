//! A Windows host answering compile-time code of a POSIX target: the calls `reach::HostCall`
//! names, in the target's numbers and records. `errno` is a cell of the program's own, which
//! only these calls set: the calls Windows makes natively report failure by their results.
// Calls the Windows memory, random and C runtime functions.
#![allow(unsafe_code)]
use std::fs::File;
use std::io::{IsTerminal, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::FileExt;
use std::sync::LazyLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_DECOMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, VirtualAlloc, VirtualFree, VirtualProtect,
};

use super::host_files::HostFiles;
use crate::interp::errno::{EBADF, EINVAL, ENOENT, ENOMEM};
use crate::interp::foreign::SyncFn;
use crate::interp::foreign::reach::{FileCall, HostCall};
use crate::interp::globals::ZeroedBlock;
use crate::interp::posix::{CLOCKS, PosixAbi, records};
use crate::interp::processors;
use crate::interp::rets::Rets;
use crate::interp::sandbox::guest::{self, fill, read_u8, read_uint, write_uint};
use crate::interp::sandbox::host_path;
use crate::interp::{Interp, Res};
use crate::ir::{ForeignId, Program};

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
    files: HostFiles,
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
    fn _localtime64_s(out: *mut [i32; 9], time: *const i64) -> i32;
    fn _putenv_s(name: *const u8, value: *const u8) -> i32;
}

/// Where the monotonic clocks count from: a clock that reads zero looks unset.
static STARTED: LazyLock<Instant> = LazyLock::new(Instant::now);

fn monotonic() -> Duration {
    Duration::from_secs(1) + STARTED.elapsed()
}

fn realtime() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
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

/// `statvfs`: what Windows says of the volume holding the path at `path`, written at `out`.
fn volume_space(abi: PosixAbi, path: u64, out: u64) -> Result<(), u64> {
    const BLOCK: u64 = 4096;

    let name = c_string(path);
    let name = std::str::from_utf8(&name[..name.len() - 1]).map_err(|_| EINVAL)?;
    let path: Vec<u16> = host_path(name)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let (mut available, mut total, mut free) = (0, 0, 0);

    // SAFETY: a zero-terminated path and three counts.
    if unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &raw mut available,
            &raw mut total,
            &raw mut free,
        )
    } == 0
    {
        return Err(ENOENT);
    }

    records::fill_volume(
        abi,
        out,
        &records::VolumeStat {
            block_size: BLOCK,
            blocks: total / BLOCK,
            free: free / BLOCK,
            available: available / BLOCK,
            // Windows counts no files.
            files: 0,
            files_free: 0,
            name_max: 255,
        },
    );
    Ok(())
}

/// The calendar date `days` after 1970-01-01, as years since 1900, months from 0, days from 1
/// and days since the start of the year.
fn civil(days: i64) -> (i64, i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_march_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_march_year + 2) / 153;
    let day = day_of_march_year - (153 * march_month + 2) / 5 + 1;
    let month = if march_month < 10 {
        march_month + 3
    } else {
        march_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let day_of_year = if month > 2 {
        day_of_march_year + 59 + i64::from(leap)
    } else {
        day_of_march_year - 306
    };

    (year - 1900, month - 1, day, day_of_year)
}

/// Fill a POSIX `struct tm` (nine `int`s, `tm_gmtoff` and `tm_zone`) at `out`.
fn write_tm(out: u64, fields: [i32; 9], offset: i64) {
    fill(out, 0, 56);

    for (i, field) in fields.into_iter().enumerate() {
        write_uint(out + i as u64 * 4, 4, field as u64);
    }

    write_uint(out + 40, 8, offset as u64);
}

/// The UTC date and time of `seconds` since 1970.
fn utc(seconds: i64) -> [i32; 9] {
    let days = seconds.div_euclid(86_400);
    let of_day = seconds.rem_euclid(86_400);
    let (year, month, day, day_of_year) = civil(days);

    [
        (of_day % 60) as i32,
        (of_day / 60 % 60) as i32,
        (of_day / 3600) as i32,
        day as i32,
        month as i32,
        year as i32,
        // 1970-01-01 was a Thursday.
        (days + 4).rem_euclid(7) as i32,
        day_of_year as i32,
        0,
    ]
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

/// The time of the clock a `clock_gettime` of `abi` names by `number`. Processor time clocks
/// are not answered.
fn clock_now(abi: PosixAbi, number: u64) -> Option<Duration> {
    let clock = CLOCKS
        .iter()
        .find(|clock| abi.clock_number(clock) == Some(number))?;

    match clock.0 {
        "CLOCK_REALTIME" | "CLOCK_REALTIME_COARSE" => Some(realtime()),
        name if !name.ends_with("CPUTIME_ID") => Some(monotonic()),
        _ => None,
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

    fn static_calendar(
        &mut self,
        interp_window: Option<&std::sync::Arc<crate::interp::Window>>,
    ) -> Option<u64> {
        if self.calendar.is_none() {
            self.calendar = Some(ZeroedBlock::in_window(interp_window, 56, 8)?);
        }

        self.calendar.as_ref().map(ZeroedBlock::addr)
    }

    /// Set the program's `errno` to Linux's `code` in its numbers; returns -1.
    fn fail(
        &mut self,
        abi: PosixAbi,
        window: Option<&std::sync::Arc<crate::interp::Window>>,
        code: u64,
    ) -> Option<u64> {
        let cell = self.errno_address(window)?;

        write_uint(cell, 4, abi.errno(code));
        Some(u64::MAX)
    }

    /// Anonymous memory or a copy of a file's bytes, anywhere the system chooses.
    fn map(&mut self, abi: PosixAbi, args: [u64; 6]) -> Option<u64> {
        let [_, length, prot, flags, descriptor, offset] = args;
        let anonymous = if abi.darwin() {
            0x1000
        } else {
            0x20
        };

        const FIXED: u64 = 0x10;
        const SHARED: u64 = 0x01;

        if length == 0 || flags & FIXED != 0 {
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
        let mut file = self.files.file(descriptor)?.try_clone().ok()?;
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
        let timespec = |out: u64, time: Duration| {
            if out != 0 {
                write_uint(out, 8, time.as_secs());
                write_uint(out + 8, 8, u64::from(time.subsec_nanos()));
            }
        };

        Some(match call {
            HostCall::Errno => self.errno_address(window)?,
            HostCall::Write if arg(0) as i32 > 2 => {
                match self.files.write(arg(0), arg(1), arg(2)) {
                    Ok(count) => count,
                    Err(code) => return self.fail(abi, window, code),
                }
            }
            HostCall::Write => {
                let count = arg(2) as usize;
                let bytes: Vec<u8> = (0..count as u64).map(|i| read_u8(arg(1) + i)).collect();
                let written = match arg(0) as i32 {
                    1 => {
                        let mut out = std::io::stdout();
                        out.write_all(&bytes).and_then(|()| out.flush())
                    }
                    2 => std::io::stderr().write_all(&bytes),
                    _ => return self.fail(abi, window, EBADF),
                };

                match written {
                    Ok(()) => count as u64,
                    Err(_) => return self.fail(abi, window, EINVAL),
                }
            }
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
                _ => return self.fail(abi, window, EINVAL),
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
                    return self.fail(abi, window, EINVAL);
                }

                0
            }
            HostCall::ClockRead | HostCall::ClockResolution => {
                let Some(time) = clock_now(abi, arg(0)) else {
                    return self.fail(abi, window, EINVAL);
                };

                timespec(
                    arg(1),
                    if call == HostCall::ClockRead {
                        time
                    } else {
                        Duration::from_nanos(100)
                    },
                );
                0
            }
            HostCall::TimeOfDay => {
                let now = realtime();

                if arg(0) != 0 {
                    // `suseconds_t` is 32 bits on macOS, padded to the structure's 16 bytes.
                    write_uint(arg(0), 8, now.as_secs());
                    write_uint(arg(0) + 8, 8, 0);
                    write_uint(
                        arg(0) + 8,
                        if abi.darwin() {
                            4
                        } else {
                            8
                        },
                        u64::from(now.subsec_micros()),
                    );
                }

                0
            }
            // A timebase of 1/1: the ticks are nanoseconds.
            HostCall::MachTicks => monotonic().as_nanos() as u64,
            HostCall::MachTimebase => {
                write_uint(arg(0), 4, 1);
                write_uint(arg(0) + 4, 4, 1);
                0
            }
            HostCall::Time => {
                let now = realtime().as_secs();

                if arg(0) != 0 {
                    write_uint(arg(0), 8, now);
                }

                now
            }
            HostCall::UtcTime | HostCall::SharedUtcTime => {
                let out = match call {
                    HostCall::UtcTime => arg(1),
                    _ => self.static_calendar(window)?,
                };

                write_tm(out, utc(read_uint(arg(0), 8) as i64), 0);
                out
            }
            HostCall::LocalTime | HostCall::SharedLocalTime => {
                let out = match call {
                    HostCall::LocalTime => arg(1),
                    _ => self.static_calendar(window)?,
                };
                let seconds = read_uint(arg(0), 8) as i64;
                let mut local = [0i32; 9];

                // SAFETY: nine `int`s of a `struct tm` and one `__time64_t`.
                if unsafe { _localtime64_s(&raw mut local, &raw const seconds) } != 0 {
                    self.fail(abi, window, EINVAL)?;
                    return Some(0);
                }

                // The offset from UTC: how far the local date and time are from the UTC ones.
                let of_day =
                    |t: [i32; 9]| i64::from(t[2]) * 3600 + i64::from(t[1]) * 60 + i64::from(t[0]);
                let universal = utc(seconds);
                let days = if local[5] == universal[5] {
                    i64::from(local[7] - universal[7]).signum()
                } else {
                    i64::from(local[5] - universal[5]).signum()
                };

                write_tm(
                    out,
                    local,
                    days * 86_400 + of_day(local) - of_day(universal),
                );
                out
            }
            HostCall::Nanosleep => {
                let seconds = read_uint(arg(0), 8);
                let nanos = read_uint(arg(0) + 8, 8);

                if nanos >= 1_000_000_000 || (seconds as i64) < 0 {
                    return self.fail(abi, window, EINVAL);
                }

                std::thread::sleep(Duration::new(seconds, nanos as u32));
                timespec(arg(1), Duration::ZERO);
                0
            }
            HostCall::MicroSleep => {
                std::thread::sleep(Duration::from_micros(arg(0) as u32 as u64));
                0
            }
            HostCall::Sleep => {
                std::thread::sleep(Duration::from_secs(arg(0) as u32 as u64));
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
                    return self.fail(abi, window, EINVAL);
                }

                for (i, &byte) in bytes[..length].iter().enumerate() {
                    write_uint(arg(0) + i as u64, 1, u64::from(byte));
                }

                0
            }
            HostCall::Map => match self.map(abi, std::array::from_fn(arg))? {
                0 => return self.fail(abi, window, ENOMEM),
                at => at,
            },
            HostCall::MapSync => {
                if self.sync(arg(0), arg(1)).is_err() {
                    return self.fail(abi, window, EINVAL);
                }

                0
            }
            HostCall::VolumeSpace => {
                if let Err(code) = volume_space(abi, arg(0), arg(1)) {
                    return self.fail(abi, window, code);
                }

                0
            }
            HostCall::Unmap => {
                if !self.unmap(arg(0), arg(1)) {
                    return self.fail(abi, window, EINVAL);
                }

                0
            }
            HostCall::Protect => {
                let (address, length, prot) = (arg(0) as *mut _, arg(1) as usize, arg(2));
                let mut old = 0;
                // SAFETY: both calls only change pages of the program's own address range, and
                // fail for a range that is not allocated.
                let done = unsafe {
                    if prot == 0 {
                        VirtualProtect(address, length, PAGE_NOACCESS, &raw mut old) != 0
                    } else {
                        !VirtualAlloc(address, length, MEM_COMMIT, protection(prot)).is_null()
                            && VirtualProtect(address, length, protection(prot), &raw mut old) != 0
                    }
                };

                if !done {
                    return self.fail(abi, window, ENOMEM);
                }

                0
            }
        })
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
    pub(in crate::interp) fn set_program_errno(&mut self, target: PosixAbi, code: u64) {
        let window = self.window.clone();

        guest::with_memory(self.memory, self.addresses, self.layout, || {
            self.foreign_host.fail(target, window.as_ref(), code);
        });
    }

    /// What the program's clock `number` reads now; `None` when this machine has no such clock.
    pub(in crate::interp) fn program_clock(
        &self,
        target: PosixAbi,
        number: u64,
    ) -> Option<Duration> {
        clock_now(target, number)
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
        let symbol = program.foreigns[id.0 as usize].symbol.as_str();
        let abi = program
            .target_os
            .zip(program.target_cpu)
            .and_then(|(os, cpu)| PosixAbi::of(os, cpu));
        let symbol = symbol.strip_suffix("$INODE64").unwrap_or(symbol);

        // Answered by the thread scheduler, which may have to block.
        if let (Some(abi), Some(fun)) = (abi, SyncFn::from_name(symbol))
            && let Some(value) = self.posix_sync(abi, fun, args)?
        {
            return Ok(Rets::from(vec![value]));
        }

        let window = self.window.clone();
        let answer = abi.and_then(|abi| {
            crate::progress::before_foreign_call();
            guest::with_memory(self.memory, self.addresses, self.layout, || {
                let host = &mut self.foreign_host;

                if let Some(call) = HostCall::from_name(symbol) {
                    return host.answer(abi, window.as_ref(), call, args);
                }

                let call = FileCall::from_name(symbol)?;

                match host.files.answer(abi, window.as_ref(), call, args)? {
                    Ok(value) => Some(value),
                    Err(failure) => {
                        host.fail(abi, window.as_ref(), failure.errno)?;
                        Some(failure.returns)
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
