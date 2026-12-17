//! Structural equality: two values are equal when they are built the same way, field by field,
//! with types that stand for an identity (a node number, the file a span names) always equal.
//!
//! ```
//! use structeq::StructEq;
//!
//! /// A number given to nodes in the order they were made.
//! struct Id(u32);
//!
//! impl<Cx: ?Sized> StructEq<Cx> for Id {
//!     fn struct_eq(&self, _: &Self, _: &Cx) -> bool {
//!         true
//!     }
//! }
//!
//! #[derive(StructEq)]
//! struct Node {
//!     id: Id,
//!     name: String,
//!     children: Vec<Node>,
//! }
//!
//! let a = Node {
//!     id: Id(1),
//!     name: "a".into(),
//!     children: vec![],
//! };
//! let b = Node {
//!     id: Id(7),
//!     name: "a".into(),
//!     children: vec![],
//! };
//! let c = Node {
//!     id: Id(1),
//!     name: "c".into(),
//!     children: vec![],
//! };
//!
//! assert!(a.struct_eq(&b, &()));
//! assert!(!a.struct_eq(&c, &()));
//! ```
//!
//! Wrappers compare what they hold, through a reference, a `Box`, an `Arc` or an `Option`.
//! Floats compare by their bits, so `0.0` and `-0.0` differ, and every `NaN` equals every other.
extern crate self as structeq;

use std::rc::Rc;
use std::sync::Arc;

pub use structeq_derive::StructEq;

/// Equality that looks at structure only. Derive it with `#[derive(StructEq)]`; a type that
/// stands for an identity implements it by returning `true`.
///
/// `Cx` is what the caller passes down to tell types how to compare (`()` when nothing varies):
/// a type whose comparison depends on it implements `StructEq<TheContext>`, and the derive for a
/// type made of such types names it with `#[struct_eq(TheContext)]`.
pub trait StructEq<Cx: ?Sized = ()> {
    /// Whether `self` and `other` are built the same way.
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool;
}

macro_rules! by_eq {
    ($($ty:ty),* $(,)?) => {
        $(impl<Cx: ?Sized> StructEq<Cx> for $ty {
            fn struct_eq(&self, other: &Self, _: &Cx) -> bool {
                self == other
            }
        })*
    };
}

by_eq!(
    (),
    bool,
    char,
    u8,
    u16,
    u32,
    u64,
    u128,
    usize,
    i8,
    i16,
    i32,
    i64,
    i128,
    isize,
    str,
    String,
    std::num::NonZeroU8,
    std::num::NonZeroU16,
    std::num::NonZeroU32,
    std::num::NonZeroU64,
);

macro_rules! by_bits {
    ($($ty:ty),*) => {
        $(impl<Cx: ?Sized> StructEq<Cx> for $ty {
            fn struct_eq(&self, other: &Self, _: &Cx) -> bool {
                self.to_bits() == other.to_bits() || (self.is_nan() && other.is_nan())
            }
        })*
    };
}

by_bits!(f32, f64);

macro_rules! through_pointer {
    ($($ptr:ident),*) => {
        $(impl<Cx: ?Sized, T: StructEq<Cx> + ?Sized> StructEq<Cx> for $ptr<T> {
            fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
                (**self).struct_eq(&**other, cx)
            }
        })*
    };
}

through_pointer!(Box, Arc, Rc);

impl<Cx: ?Sized, T: StructEq<Cx> + ?Sized> StructEq<Cx> for &T {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        (**self).struct_eq(*other, cx)
    }
}

impl<Cx: ?Sized, T: StructEq<Cx>> StructEq<Cx> for Option<T> {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        match (self, other) {
            (Some(a), Some(b)) => a.struct_eq(b, cx),
            (None, None) => true,
            _ => false,
        }
    }
}

impl<Cx: ?Sized, T: StructEq<Cx>, E: StructEq<Cx>> StructEq<Cx> for Result<T, E> {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        match (self, other) {
            (Ok(a), Ok(b)) => a.struct_eq(b, cx),
            (Err(a), Err(b)) => a.struct_eq(b, cx),
            _ => false,
        }
    }
}

impl<Cx: ?Sized, T: StructEq<Cx>> StructEq<Cx> for [T] {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        self.len() == other.len() && self.iter().zip(other).all(|(a, b)| a.struct_eq(b, cx))
    }
}

impl<Cx: ?Sized, T: StructEq<Cx>, const N: usize> StructEq<Cx> for [T; N] {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        self[..].struct_eq(&other[..], cx)
    }
}

impl<Cx: ?Sized, T: StructEq<Cx>> StructEq<Cx> for Vec<T> {
    fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
        self[..].struct_eq(&other[..], cx)
    }
}

macro_rules! tuples {
    ($(($($name:ident $at:tt),+)),* $(,)?) => {
        $(impl<Cx: ?Sized, $($name: StructEq<Cx>),+> StructEq<Cx> for ($($name,)+) {
            fn struct_eq(&self, other: &Self, cx: &Cx) -> bool {
                true $(&& self.$at.struct_eq(&other.$at, cx))+
            }
        })*
    };
}

tuples!((A 0), (A 0, B 1), (A 0, B 1, C 2), (A 0, B 1, C 2, D 3));

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(StructEq)]
    enum Shape {
        Unit,
        Tuple(u32, String),
        Named {
            a: Option<f64>,
            b: Vec<Shape>,
        },
    }

    fn eq<T: StructEq>(a: &T, b: &T) -> bool {
        a.struct_eq(b, &())
    }

    #[test]
    fn variants_and_fields_decide() {
        let named = |a, b| Shape::Named {
            a,
            b,
        };

        assert!(eq(&Shape::Unit, &Shape::Unit));
        assert!(!eq(&Shape::Unit, &Shape::Tuple(1, "x".into())));
        assert!(eq(
            &Shape::Tuple(1, "x".into()),
            &Shape::Tuple(1, "x".into())
        ));
        assert!(!eq(
            &Shape::Tuple(1, "x".into()),
            &Shape::Tuple(2, "x".into())
        ));
        assert!(eq(
            &named(Some(1.5), vec![Shape::Unit]),
            &named(Some(1.5), vec![Shape::Unit])
        ));
        assert!(!eq(
            &named(Some(1.5), vec![Shape::Unit]),
            &named(Some(1.5), vec![])
        ));
        assert!(!eq(&named(None, vec![]), &named(Some(0.0), vec![])));
    }

    #[test]
    fn floats_compare_by_bits() {
        assert!(eq(&f64::NAN, &f64::NAN));
        assert!(eq(&f64::NAN, &-f64::NAN));
        assert!(!eq(&0.0f64, &-0.0));
    }

    /// A context the types below read: whether text counts.
    struct Loose(bool);

    struct Text(String);

    impl StructEq<Loose> for Text {
        fn struct_eq(&self, other: &Self, cx: &Loose) -> bool {
            cx.0 || self.0 == other.0
        }
    }

    #[derive(StructEq)]
    #[struct_eq(Loose)]
    struct Holder(Text, u8);

    #[test]
    fn the_context_reaches_every_field() {
        let (a, b) = (Holder(Text("a".into()), 1), Holder(Text("b".into()), 1));

        assert!(!a.struct_eq(&b, &Loose(false)));
        assert!(a.struct_eq(&b, &Loose(true)));
        assert!(!a.struct_eq(&Holder(Text("a".into()), 2), &Loose(true)));
    }
}
