//! What a foreign call's arguments are. Each table of calls (`calls!`) writes a row's
//! parameters with these types, and the table turns a call's raw words into a typed request, so
//! an answer never picks an argument by its position.
use super::files::Fd;
use super::sandbox::guest::read_u8;

/// A type a parameter of a foreign procedure has, read from the word that carries it.
pub(in crate::interp) trait Param {
    fn read(word: u64) -> Self;
}

/// A pointer into the program's memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) struct GuestAddr(pub u64);

/// A pointer to a zero-terminated string, read only when the answer needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) struct Text(pub GuestAddr);

/// The folder descriptor of an `*at` call, which may be the C library's `AT_FDCWD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) struct AtFolder(pub i32);

/// `open`'s flags, in the C library's numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) struct OpenFlags(pub u32);

/// A file's permission bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::interp) struct Mode(pub u32);

impl Param for crate::interp::windows_types::Handle {
    fn read(word: u64) -> Self {
        Self(word)
    }
}

impl Param for GuestAddr {
    fn read(word: u64) -> Self {
        GuestAddr(word)
    }
}

impl Param for Text {
    fn read(word: u64) -> Self {
        Text(GuestAddr(word))
    }
}

impl Text {
    /// The bytes up to the terminator; `None` for a null pointer.
    pub(in crate::interp) fn bytes(self) -> Option<Vec<u8>> {
        let GuestAddr(address) = self.0;

        if address == 0 {
            return None;
        }

        let mut bytes = Vec::new();

        loop {
            match read_u8(address + bytes.len() as u64) {
                0 => return Some(bytes),
                byte => bytes.push(byte),
            }
        }
    }
}

impl Param for AtFolder {
    fn read(word: u64) -> Self {
        AtFolder(word as u32 as i32)
    }
}

impl Param for OpenFlags {
    fn read(word: u64) -> Self {
        OpenFlags(word as u32)
    }
}

impl Param for Mode {
    fn read(word: u64) -> Self {
        Mode(word as u32 & 0o7777)
    }
}

impl Param for Fd {
    fn read(word: u64) -> Self {
        Fd::from_arg(word)
    }
}

/// An `int`.
impl Param for i32 {
    fn read(word: u64) -> Self {
        word as u32 as i32
    }
}

/// An `off_t` or a `long`.
impl Param for i64 {
    fn read(word: u64) -> Self {
        word as i64
    }
}

/// An `unsigned int`, such as a `clockid_t` or `useconds_t`.
impl Param for u32 {
    fn read(word: u64) -> Self {
        word as u32
    }
}

/// A `size_t`.
impl Param for u64 {
    fn read(word: u64) -> Self {
        word
    }
}

/// A table of foreign calls, one row each:
///
/// `Call(parameter: Type, ..) = "name" | "other name" => how it fails,`
///
/// It makes the enum of calls, found by name, and the enum of requests, which holds each call's
/// arguments as the row types them.
macro_rules! calls {
    (
        $(#[$doc:meta])*
        $vis:vis enum $calls:ident => $requests:ident, fails: $fails:ty;
        $($call:ident($($parameter:ident: $kind:ty),*) = $($name:literal)|+ => $how:expr,)+
    ) => {
        $crate::interp::params::calls! {
            $(#[$doc])*
            $vis enum $calls => $requests;
            $($call($($parameter: $kind),*) = $($name)|+,)+
        }

        impl $calls {
            fn fails(self) -> $fails {
                match self {
                    $($calls::$call => $how,)+
                }
            }
        }
    };
    (
        $(#[$doc:meta])*
        $vis:vis enum $calls:ident => $requests:ident;
        $($call:ident($($parameter:ident: $kind:ty),*) = $($name:literal)|+,)+
    ) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis enum $calls {
            $($call,)+
        }

        /// A call with its arguments.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        $vis enum $requests {
            $($call { $($parameter: $kind),* },)+
        }

        impl $calls {
            /// Every call of the table.
            #[cfg(test)]
            #[allow(dead_code, reason = "not every table is walked by a test")]
            $vis const ALL: &'static [$calls] = &[$($calls::$call),+];

            /// The call's first name.
            #[cfg(test)]
            #[allow(dead_code, reason = "not every table is walked by a test")]
            $vis fn name(self) -> &'static str {
                match self {
                    $($calls::$call => [$($name),+][0],)+
                }
            }

            /// The call named `symbol`; Darwin's x86-64 ending for the 64-bit-inode records
            /// (`stat$INODE64`) is not part of the name.
            $vis fn from_name(symbol: &str) -> Option<$calls> {
                let symbol = symbol.strip_suffix("$INODE64").unwrap_or(symbol);

                Some(match symbol {
                    $($($name)|+ => $calls::$call,)+
                    _ => return None,
                })
            }

            /// `args` as the parameters of this call; a missing one (an optional C argument)
            /// reads as zero.
            #[inline(always)]
            fn request(self, args: &[u64]) -> $requests {
                #[allow(unused_mut, unused_variables)]
                let mut words = args.iter().copied();
                #[allow(unused_mut, unused_variables)]
                let mut next = || words.next().unwrap_or(0);

                match self {
                    $($calls::$call => $requests::$call {
                        $($parameter: <$kind as $crate::interp::params::Param>::read(next())),*
                    },)+
                }
            }
        }
    };
}

pub(in crate::interp) use calls;
