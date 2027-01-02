//! Finding what a build needs from the machine: the linker, archiver, sysroot, builtins and
//! runner for a target, and the one note that says how to get a missing piece.
//!
//! See `docs/targets/toolchain-discovery.md`. Every lookup reads the machine through [`Host`], so
//! tests describe a machine with [`testing::FakeHost`] instead of needing one. A lookup returns the
//! tool or a [`Missing`] with an install note; none switches to another toolchain quietly.
//!
//! This crate depends on `jaic` for the target model, so `jaic` cannot use it. The interpreter needs the
//! Windows SDK's `LIB` folders, so the Visual Studio and SDK lookup stays in `jaic`
//! (`c_runtime/discover.rs`, on `find-msvc-tools`). The driver passes the interpreter the library folders
//! found here, and why a library it looked for is missing (`jaic::interp::set_library_dirs`,
//! `set_missing_libraries`).
pub mod android;
pub mod apple;
pub mod builtins;
pub mod cache;
pub mod found;
pub mod host;
pub mod libclang;
pub mod linker;
pub mod linker_name;
pub mod lookup;
pub mod msvc;
pub mod names;
pub mod native_libs;
pub mod overrides;
pub mod package;
pub mod pins;
pub mod quiet_crash;
pub mod stop_with_parent;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use found::{Found, Missing, Origin, tilde};
pub use host::{Host, Os, System};
pub use lookup::Lookup;
pub use overrides::Overrides;
