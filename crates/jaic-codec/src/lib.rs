//! A plain binary form for the values the compiler keeps on disk between runs.
//!
//! Integers are written little-endian at their own width, a length is a `u64`, and an enum is
//! the number of its variant (`u32`) and then its fields. Reading never panics: a value that
//! the bytes do not hold is `None`.
//!
//! ```
//! use jaic_codec::{Codec, Decode, Encode, Reader};
//!
//! #[derive(Codec, PartialEq, Debug)]
//! enum Shape {
//!     Point,
//!     Line {
//!         from: u8,
//!         to: u8,
//!     },
//! }
//!
//! let mut bytes = Vec::new();
//!
//! Shape::Line {
//!     from: 1,
//!     to: 2,
//! }
//! .encode(&mut bytes);
//!
//! let mut reader = Reader::new(&bytes);
//!
//! assert_eq!(
//!     Shape::decode(&mut reader),
//!     Some(Shape::Line {
//!         from: 1,
//!         to: 2
//!     })
//! );
//! assert!(reader.is_empty());
//! ```
use std::sync::Arc;

pub use jaic_codec_derive::Codec;

/// A value that can be written.
pub trait Encode {
    fn encode(&self, out: &mut Vec<u8>);
}

/// A value that can be read back from what [`Encode`] wrote.
pub trait Decode: Sized {
    fn decode(input: &mut Reader<'_>) -> Option<Self>;
}

/// The bytes being read.
pub struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader {
            bytes,
        }
    }

    /// Whether every byte has been read.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The next `n` bytes.
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.bytes.split_at_checked(n)?;

        self.bytes = rest;
        Some(head)
    }

    /// A length that the rest of the bytes could still hold at one byte an element.
    fn length(&mut self) -> Option<usize> {
        let n = usize::try_from(u64::decode(self)?).ok()?;

        (n <= self.bytes.len().saturating_mul(8).max(64)).then_some(n)
    }
}

macro_rules! numbers {
    ($($ty:ty),*) => {$(
        #[allow(
            clippy::disallowed_methods,
            reason = "the byte order of a cache file, not of program data"
        )]
        impl Encode for $ty {
            fn encode(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
        }

        #[allow(
            clippy::disallowed_methods,
            reason = "the byte order of a cache file, not of program data"
        )]
        impl Decode for $ty {
            fn decode(input: &mut Reader<'_>) -> Option<Self> {
                Some(<$ty>::from_le_bytes(input.take(size_of::<$ty>())?.try_into().ok()?))
            }
        }
    )*};
}

numbers!(u8, u16, u32, u64, u128, i8, i16, i32, i64, i128, f32, f64);

impl Encode for usize {
    fn encode(&self, out: &mut Vec<u8>) {
        (*self as u64).encode(out);
    }
}

impl Decode for usize {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        usize::try_from(u64::decode(input)?).ok()
    }
}

impl Encode for bool {
    fn encode(&self, out: &mut Vec<u8>) {
        out.push(u8::from(*self));
    }
}

impl Decode for bool {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        match u8::decode(input)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Encode for str {
    fn encode(&self, out: &mut Vec<u8>) {
        (self.len() as u64).encode(out);
        out.extend_from_slice(self.as_bytes());
    }
}

impl Encode for String {
    fn encode(&self, out: &mut Vec<u8>) {
        self.as_str().encode(out);
    }
}

impl Decode for String {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        let n = usize::decode(input)?;

        String::from_utf8(input.take(n)?.to_vec()).ok()
    }
}

impl Encode for Arc<str> {
    fn encode(&self, out: &mut Vec<u8>) {
        (**self).encode(out);
    }
}

impl Decode for Arc<str> {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        String::decode(input).map(Into::into)
    }
}

impl Encode for Arc<[u8]> {
    fn encode(&self, out: &mut Vec<u8>) {
        (self.len() as u64).encode(out);
        out.extend_from_slice(self);
    }
}

impl Decode for Arc<[u8]> {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        let n = usize::decode(input)?;

        Some(input.take(n)?.into())
    }
}

impl<T: Encode> Encode for [T] {
    fn encode(&self, out: &mut Vec<u8>) {
        (self.len() as u64).encode(out);

        for item in self {
            item.encode(out);
        }
    }
}

impl<T: Encode> Encode for Vec<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        self.as_slice().encode(out);
    }
}

impl<T: Decode> Decode for Vec<T> {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        let n = input.length()?;
        let mut items = Vec::with_capacity(n.min(1 << 16));

        for _ in 0..n {
            items.push(T::decode(input)?);
        }

        Some(items)
    }
}

impl<T: Encode> Encode for Option<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Some(value) => {
                out.push(1);
                value.encode(out);
            }
            None => out.push(0),
        }
    }
}

impl<T: Decode> Decode for Option<T> {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        match u8::decode(input)? {
            0 => Some(None),
            1 => Some(Some(T::decode(input)?)),
            _ => None,
        }
    }
}

impl<T: Encode + ?Sized> Encode for Box<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        (**self).encode(out);
    }
}

impl<T: Decode> Decode for Box<T> {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        T::decode(input).map(Box::new)
    }
}

impl<T: Encode> Encode for Arc<T> {
    fn encode(&self, out: &mut Vec<u8>) {
        (**self).encode(out);
    }
}

impl<T: Decode> Decode for Arc<T> {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        T::decode(input).map(Arc::new)
    }
}

impl<T: Encode + ?Sized> Encode for &T {
    fn encode(&self, out: &mut Vec<u8>) {
        (**self).encode(out);
    }
}

macro_rules! tuples {
    ($(($($name:ident $at:tt),*))*) => {$(
        impl<$($name: Encode),*> Encode for ($($name,)*) {
            fn encode(&self, out: &mut Vec<u8>) {
                $(self.$at.encode(out);)*
            }
        }

        impl<$($name: Decode),*> Decode for ($($name,)*) {
            fn decode(input: &mut Reader<'_>) -> Option<Self> {
                Some(($($name::decode(input)?,)*))
            }
        }
    )*};
}

tuples! {
    (A 0)
    (A 0, B 1)
    (A 0, B 1, C 2)
    (A 0, B 1, C 2, D 3)
}

impl<T: Encode, const N: usize> Encode for [T; N] {
    fn encode(&self, out: &mut Vec<u8>) {
        for item in self {
            item.encode(out);
        }
    }
}

impl<T: Decode, const N: usize> Decode for [T; N] {
    fn decode(input: &mut Reader<'_>) -> Option<Self> {
        let items: Vec<T> = (0..N).map(|_| T::decode(input)).collect::<Option<_>>()?;

        items.try_into().ok()
    }
}

/// `value` as bytes.
pub fn to_bytes<T: Encode>(value: &T) -> Vec<u8> {
    let mut out = Vec::new();

    value.encode(&mut out);
    out
}

/// The value `bytes` hold, or `None` when they do not hold exactly one.
pub fn from_bytes<T: Decode>(bytes: &[u8]) -> Option<T> {
    let mut reader = Reader::new(bytes);
    let value = T::decode(&mut reader)?;

    reader.is_empty().then_some(value)
}
