//! Anonymous private mappings owned by one sandbox; no file mappings or executable pages.
use std::sync::Arc;

use super::SandboxHost;
use crate::interp::errno::Errno;
use crate::interp::host_pages::{self, Access};
use crate::interp::mapping::{self, MapCall, Mappings, Request};

/// The most address space one sandbox host maps in total. Compile-time code that maps without
/// freeing would otherwise reserve memory for as long as the compiler runs.
pub(super) const MAX_MAPPED_BYTES: u64 = 1 << 30;

pub(super) fn page_size() -> u64 {
    host_pages::page_size() as u64
}

/// The host pages under a mapping: one reservation, released once every part of the mapping
/// is unmapped.
struct Reservation {
    base: usize,
    len: usize,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        host_pages::release(self.base, self.len);
    }
}

#[derive(Clone)]
enum Backing {
    /// Host pages: the mapping holds its reservation until the last part is unmapped.
    Host {
        _pages: Arc<Reservation>,
    },
    Window(Arc<crate::interp::Window>),
}

/// A private anonymous mapping, or what `munmap` left of one: host address space, or a page
/// range of the program's window, where `base` is the program address.
pub(super) struct Mapping {
    pub base: u64,
    pub len: u64,
    backing: Backing,
}

/// The access C's `PROT_READ` (1) and `PROT_WRITE` (2) bits ask for; write implies read, as on
/// the hardware the sandbox runs on.
fn access(prot: u64) -> Access {
    match prot & 3 {
        0 => Access::None,
        1 => Access::Read,
        _ => Access::ReadWrite,
    }
}

impl Mapping {
    /// `len` bytes of fresh zeroed pages with `prot`, in the program's window when it has one.
    fn reserve(len: u64, prot: u64, window: Option<&Arc<crate::interp::Window>>) -> Option<Self> {
        let mapping = if let Some(window) = window {
            Self {
                base: window.alloc_pages(len as usize)?,
                len,
                backing: Backing::Window(window.clone()),
            }
        } else {
            let base = host_pages::reserve(len as usize)?;

            Self {
                base: base as u64,
                len,
                backing: Backing::Host {
                    _pages: Arc::new(Reservation {
                        base,
                        len: len as usize,
                    }),
                },
            }
        };
        // A window's pages are committed already; a fresh reservation's are not.
        let ok = match &mapping.backing {
            Backing::Window(_) => mapping.protect(mapping.base, len, prot),
            Backing::Host {
                ..
            } => host_pages::commit(mapping.base as usize, len as usize, access(prot)),
        };

        ok.then_some(mapping)
    }

    /// The host address of program address `addr` in this mapping.
    fn host(&self, addr: u64) -> usize {
        match &self.backing {
            Backing::Host {
                ..
            } => addr as usize,
            Backing::Window(window) => window.addresses().host(addr).0 as usize,
        }
    }

    fn protect(&self, base: u64, len: u64, prot: u64) -> bool {
        host_pages::protect(self.host(base), len as usize, access(prot))
    }

    /// Give back `base..base + len`, a page range of this mapping.
    fn unmap(&self, base: u64, len: u64) -> bool {
        match &self.backing {
            Backing::Window(window) => {
                window.free_pages(base, len as usize);
                true
            }
            Backing::Host {
                ..
            } => host_pages::decommit(base as usize, len as usize),
        }
    }

    /// The part `base..base + len` of this mapping, sharing its pages.
    fn part(&self, base: u64, len: u64) -> Self {
        Self {
            base,
            len,
            backing: self.backing.clone(),
        }
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        if self.len != 0 {
            crate::interp::probe::invalidate();
            self.unmap(self.base, self.len);
        }
    }
}

/// `length` in whole pages; none of nothing, or of more than an address range holds.
fn whole_pages(length: u64) -> Option<u64> {
    let page = page_size();

    length
        .checked_add(page - 1)
        .map(|n| n / page * page)
        .filter(|&n| n > 0 && isize::try_from(n).is_ok())
}

/// Private anonymous mappings of the sandbox's own, and only parts of those are changed or
/// given back. Nothing is ever executable.
impl Mappings for SandboxHost {
    type Error = Errno;

    fn number(&self, error: Errno) -> u64 {
        error.returned()
    }

    fn fail(&mut self, error: Errno) -> u64 {
        self.set_errno(error)
    }

    fn map(&mut self, request: Request) -> Option<Result<u64, Errno>> {
        Some(self.map_pages(request))
    }

    fn unmap(&mut self, address: u64, length: u64) -> Option<Result<(), Errno>> {
        Some(self.unmap_pages(address, length))
    }

    fn protect(&mut self, address: u64, length: u64, protection: u64) -> Option<Result<(), Errno>> {
        Some(self.owned_range(address, length).and_then(|(key, length)| {
            if protection & !3 != 0 {
                return Err(Errno::PERM);
            }

            let mapping = &self.mappings[&key];

            if mapping.protect(address, length, protection) {
                Ok(())
            } else {
                Err(Errno::INVAL)
            }
        }))
    }

    /// Not offered: `MapCall::sandboxed` leaves these out.
    fn sync(&mut self, _: u64, _: u64, _: u64) -> Option<Result<(), Errno>> {
        None
    }

    fn advise(&mut self, _: u64, _: u64, _: u64, _: bool) -> Option<Result<(), Errno>> {
        None
    }

    fn lock(&mut self, _: u64, _: u64, _: bool) -> Option<Result<(), Errno>> {
        None
    }
}

impl SandboxHost {
    pub(super) fn mapping_call(&mut self, call: MapCall, args: &[u64]) -> Option<u64> {
        mapping::answer(self, call, args)
    }

    fn map_pages(&mut self, request: Request) -> Result<u64, Errno> {
        let length = whole_pages(request.length).ok_or(Errno::INVAL)?;
        let anonymous = if self.darwin_files {
            0x1000
        } else {
            0x20
        };

        if request.flags != 2 | anonymous
            || request.descriptor as u32 != u32::MAX
            || request.offset != 0
            || request.protection & !3 != 0
        {
            return Err(Errno::PERM);
        }

        if self.mapped_bytes.saturating_add(length) > self.map_limit.unwrap_or(MAX_MAPPED_BYTES) {
            return Err(Errno::NOMEM);
        }

        let mapping = Mapping::reserve(length, request.protection, self.window.as_ref())
            .ok_or(Errno::NOMEM)?;

        self.mapped_bytes += length;
        let base = mapping.base;

        self.mappings.insert(base, mapping);
        Ok(base)
    }

    /// The key of the mapping that holds all of `length` bytes at the page-aligned `base`, and
    /// the length in whole pages.
    fn owned_range(&self, base: u64, length: u64) -> Result<(u64, u64), Errno> {
        let length = whole_pages(length).ok_or(Errno::INVAL)?;

        if !base.is_multiple_of(page_size()) {
            return Err(Errno::INVAL);
        }

        let end = base.checked_add(length).ok_or(Errno::INVAL)?;
        let (&key, mapping) = self
            .mappings
            .range(..=base)
            .next_back()
            .ok_or(Errno::INVAL)?;

        if end > mapping.base + mapping.len {
            return Err(Errno::INVAL);
        }

        Ok((key, length))
    }

    fn unmap_pages(&mut self, base: u64, length: u64) -> Result<(), Errno> {
        let (key, length) = self.owned_range(base, length)?;
        let end = base + length;
        let mut mapping = self.mappings.remove(&key).expect("owned mapping");

        if !mapping.unmap(base, length) {
            self.mappings.insert(key, mapping);
            return Err(Errno::INVAL);
        }

        self.mapped_bytes -= length;
        let old_end = mapping.base + mapping.len;

        mapping.len = 0;

        if key < base {
            self.mappings.insert(key, mapping.part(key, base - key));
        }

        if end < old_end {
            self.mappings.insert(end, mapping.part(end, old_end - end));
        }

        Ok(())
    }

    /// The `syscall`s of a sandboxed program, which map and release memory and nothing else:
    /// Linux x86-64 numbers. Only ranges the sandbox mapped are touched; anything else is -1.
    pub(super) fn memory_syscall(&mut self, args: &[u64; 7]) -> u64 {
        const MMAP: u64 = 9;
        const MUNMAP: u64 = 11;
        const MADVISE: u64 = 28;
        let [number, rest @ ..] = *args;
        let arg = |i: usize| rest[i];

        if self.darwin_files {
            return u64::MAX;
        }

        let result = match number {
            MMAP => self.mapping_call(MapCall::Map, &rest),
            MUNMAP => self.mapping_call(MapCall::Unmap, &rest),
            MADVISE => self
                .mapped_host(arg(0), arg(1))
                .and_then(|host| crate::interp::native::syscall(&[MADVISE, host, arg(1), arg(2)]))
                .map(|value| value as u64),
            _ => None,
        };

        result.unwrap_or(u64::MAX)
    }

    /// The host address of `base..base + len`, when one mapping of this sandbox holds it all.
    fn mapped_host(&self, base: u64, len: u64) -> Option<u64> {
        let (_, mapping) = self.mappings.range(..=base).next_back()?;
        let end = base.checked_add(len)?;

        (end <= mapping.base + mapping.len).then(|| mapping.host(base) as u64)
    }
}
