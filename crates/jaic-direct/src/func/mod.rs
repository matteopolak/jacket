//! Lowering one function: analysis, frame, allocator, calls and the per-block loop.
pub mod alloc;
pub mod analysis;
pub mod calls;
pub mod cx;
pub mod frame;
pub(crate) mod layout;
pub mod locals;
pub mod lower;
pub mod nulls;
pub(crate) mod parts;
pub mod reference;
