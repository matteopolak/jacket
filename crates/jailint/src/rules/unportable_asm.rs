//! `unportable_asm`: an `#asm` block in code built for a CPU that cannot hold it.
//!
//! ```jai
//! first_set :: (x: u64) -> s64 {
//!     n: s64;
//!     #asm { bsf.q n, x; } // a build for arm64 stops here
//!     return n;
//! }
//! ```
//!
//! An `#asm` block is x86-64 and an `#asm ARM64` block is arm64, so one that goes into the
//! program belongs under `#if CPU == .X64` or `#if CPU == .ARM64`, with a plain path in the
//! `else`. With the rule on, `jailint` compiles each file for every CPU of
//! `[lint.portability] cpus` (`x64` and `arm64` unless it says otherwise; `wasm32` too if
//! listed), so the findings are the same on every machine. A block that only compile time runs
//! is never reported. A procedure nothing calls is checked; one that is never instantiated (a
//! polymorph or `#expand` without a use) is not.
//!
//! A file that builds for some CPUs says so in a `[lint.portability.platforms]` glob or a
//! `// jailint: platforms(x64)` comment. A project that names only `x64` gets no findings. Off by
//! default.
use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "unportable_asm",
    check,
    scope: super::Scope::File,
};

/// Registered so the rule has a name, a level and a summary; the driver does the work.
pub(crate) fn check(_cx: &Cx, _out: &mut Vec<Finding>) {
}
