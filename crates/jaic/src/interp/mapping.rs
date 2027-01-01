//! Mapped memory: the `mmap` family of a POSIX C library, over any kind of world.
//!
//! [`Mappings`] is what a world does. The machine's own mappings, for a program of another
//! POSIX system, are in `posix/memory.rs`; a Windows machine's are in
//! `foreign/answers/windows_host.rs`; the sandbox's private anonymous ones in
//! `sandbox/virtual_memory.rs`. The table below describes each call once, and [`answer`]
//! decodes it and reports errors as the call does. Flags, protections and advice reach a world
//! in the numbers of the program's system, which only the world that needs them translates.
use super::params::{GuestAddr, calls};

calls! {
    /// A procedure that maps memory or changes what is mapped.
    pub(super) enum MapCall => MapRequest, fails: Fails;
    Map(address: GuestAddr, length: u64, protection: u64, flags: u64, descriptor: u64, offset: u64) = "mmap" | "mmap64" => Fails::MinusOne,
    Unmap(address: GuestAddr, length: u64) = "munmap" => Fails::MinusOne,
    Protect(address: GuestAddr, length: u64, protection: u64) = "mprotect" => Fails::MinusOne,
    Sync(address: GuestAddr, length: u64, flags: u64) = "msync" => Fails::MinusOne,
    Advise(address: GuestAddr, length: u64, advice: u64) = "madvise" => Fails::MinusOne,
    PosixAdvise(address: GuestAddr, length: u64, advice: u64) = "posix_madvise" => Fails::Returned,
    Lock(address: GuestAddr, length: u64) = "mlock" => Fails::MinusOne,
    Unlock(address: GuestAddr, length: u64) = "munlock" => Fails::MinusOne,
}

impl MapCall {
    /// Whether the sandbox answers the call.
    pub(super) fn sandboxed(self) -> bool {
        matches!(self, MapCall::Map | MapCall::Unmap | MapCall::Protect)
    }

    /// Whether a Windows host answers the call.
    pub(super) fn on_windows(self) -> bool {
        self.sandboxed() || self == MapCall::Sync
    }
}

/// How a failed call reports its error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fails {
    /// -1 (`MAP_FAILED`), with `errno` set.
    MinusOne,
    /// The error number itself.
    Returned,
}

/// What `mmap` asks for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Request {
    /// Where the program would like the mapping; 0 leaves it to the system.
    #[cfg_attr(
        not(unix),
        expect(
            dead_code,
            reason = "only a Unix host passes the wish on to its system"
        )
    )]
    pub address: u64,
    pub length: u64,
    /// `PROT_READ` 1, `PROT_WRITE` 2 and `PROT_EXEC` 4, the same everywhere.
    pub protection: u64,
    /// `MAP_*`, in the program's numbers.
    pub flags: u64,
    pub descriptor: u64,
    pub offset: u64,
}

/// The mappings of one kind of world. `None` from any operation: the world has no answer for
/// those arguments, and the call is refused by name.
pub(super) trait Mappings {
    /// How this world numbers errors.
    type Error: Copy;

    /// `error` as a call that returns it does.
    fn number(&self, error: Self::Error) -> u64;

    /// What a call that fails with `error` returns, setting `errno`.
    fn fail(&mut self, error: Self::Error) -> u64;

    /// The address of the new mapping.
    fn map(&mut self, request: Request) -> Option<Result<u64, Self::Error>>;

    fn unmap(&mut self, address: u64, length: u64) -> Option<Result<(), Self::Error>>;

    fn protect(
        &mut self,
        address: u64,
        length: u64,
        protection: u64,
    ) -> Option<Result<(), Self::Error>>;

    /// `msync`, with `MS_*` in the program's numbers.
    fn sync(&mut self, address: u64, length: u64, flags: u64) -> Option<Result<(), Self::Error>>;

    /// `madvise`, and `posix_madvise` with `posix`.
    fn advise(
        &mut self,
        address: u64,
        length: u64,
        advice: u64,
        posix: bool,
    ) -> Option<Result<(), Self::Error>>;

    /// `mlock`, and `munlock` without `lock`.
    fn lock(&mut self, address: u64, length: u64, lock: bool) -> Option<Result<(), Self::Error>>;
}

/// Performs `call` on `world`. `None`: the world cannot.
pub(super) fn answer<W: Mappings>(world: &mut W, call: MapCall, args: &[u64]) -> Option<u64> {
    use MapRequest as R;

    let done = |result: Result<(), W::Error>| result.map(|()| 0);
    let result = match call.request(args) {
        R::Map {
            address,
            length,
            protection,
            flags,
            descriptor,
            offset,
        } => world.map(Request {
            address: address.0,
            length,
            protection,
            flags,
            descriptor,
            offset,
        })?,
        R::Unmap {
            address,
            length,
        } => done(world.unmap(address.0, length)?),
        R::Protect {
            address,
            length,
            protection,
        } => done(world.protect(address.0, length, protection)?),
        R::Sync {
            address,
            length,
            flags,
        } => done(world.sync(address.0, length, flags)?),
        R::Advise {
            address,
            length,
            advice,
        } => done(world.advise(address.0, length, advice, false)?),
        R::PosixAdvise {
            address,
            length,
            advice,
        } => done(world.advise(address.0, length, advice, true)?),
        R::Lock {
            address,
            length,
        } => done(world.lock(address.0, length, true)?),
        R::Unlock {
            address,
            length,
        } => done(world.lock(address.0, length, false)?),
    };

    Some(match result {
        Ok(value) => value,
        Err(error) => match call.fails() {
            Fails::Returned => world.number(error),
            Fails::MinusOne => world.fail(error),
        },
    })
}
