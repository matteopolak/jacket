//! Reading [`Options`] through accessors, each of which says what a module that reads it
//! depends on (module cache (`crates/jaic/src/sema/unit_cache/mod.rs`)).
//!
//! Every field is classified: `Observed` (a module that reads it depends on its value),
//! `Target` (part of the base key of every module) or `Ignored` with the reason it cannot change
//! what a module is. [`classified`] destructures `Options`, so a field added without a
//! classification does not compile. Writes still go to the public fields.
use std::cell::Cell;
use std::path::PathBuf;

use super::{DeadCode, HostPlatform, Options, PackageImports};
use crate::layout::DataLayout;
use crate::target::{TargetCpu, TargetOs};
use crate::wide_float::WideFloat;

/// What reading an option means for the module that reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The module depends on the value.
    Observed,
    /// The value is part of the base key of every module.
    Target,
    /// The value cannot change what a module is, for the reason given.
    Ignored(&'static str),
}

/// Every option, in declaration order, with its classification.
pub const FIELDS: &[(&str, Kind)] = &[
    ("os", Kind::Target),
    ("cpu", Kind::Target),
    ("host", Kind::Observed),
    ("layout", Kind::Target),
    (
        "import_paths",
        Kind::Ignored("its effect is the resolved path of each import, recorded as probes"),
    ),
    (
        "bindings",
        Kind::Ignored("its effect is the resolved path of each import, recorded as probes"),
    ),
    (
        "package_imports",
        Kind::Ignored("its effect is the resolved path of each import, recorded as probes"),
    ),
    (
        "preload",
        Kind::Ignored("its effect is the resolved path of each import, recorded as probes"),
    ),
    (
        "preload_stdlib",
        Kind::Ignored("its effect is the resolved path of each import, recorded as probes"),
    ),
    ("runtime_support", Kind::Observed),
    ("temporary_storage_size", Kind::Observed),
    ("array_bounds_check", Kind::Observed),
    ("null_pointer_check", Kind::Observed),
    ("arithmetic_overflow_check", Kind::Observed),
    ("cast_bounds_check", Kind::Observed),
    ("stack_trace", Kind::Observed),
    ("debug_info", Kind::Observed),
    ("long_double", Kind::Target),
    ("own_long_double", Kind::Target),
    ("msvc", Kind::Target),
    ("abi", Kind::Target),
    ("dead_code", Kind::Observed),
    ("check_unused_in", Kind::Observed),
    ("module_entry", Kind::Observed),
    ("entry_point", Kind::Observed),
    ("runtime_entry_point", Kind::Observed),
    ("runtime_initialization", Kind::Observed),
    ("backtrace_on_crash", Kind::Observed),
    (
        "eval_step_limit",
        Kind::Ignored(
            "a run that finished is valid under any limit at least the steps it used; a run that hit it is not cached",
        ),
    ),
    (
        "eval_step_flag",
        Kind::Ignored("only names the flag in the message of an exhausted budget"),
    ),
    (
        "defer_library_bodies",
        Kind::Ignored("changes which bodies exist, not what a body is"),
    ),
    (
        "verify_stored_bodies",
        Kind::Ignored("a test of the cache that lowers a body that was stored as well"),
    ),
    ("keep_expression_types", Kind::Observed),
    (
        "names_without_positions",
        Kind::Ignored("renames the functions of a finished program, after anything is kept"),
    ),
    (
        "unit_cache",
        Kind::Ignored("where stored units are read from; a stored unit stands for its source"),
    ),
    (
        "library_state",
        Kind::Ignored("names the state of the library the cache is read for, which keys it"),
    ),
    (
        "unit_store",
        Kind::Ignored("where stored units are read from; a stored unit stands for its source"),
    ),
];

/// The classification of `options`' fields. It names every field of [`Options`] in a pattern
/// without `..`: a new field is a compile error here until it has an entry in [`FIELDS`].
pub fn classified(options: &Options) -> &'static [(&'static str, Kind)] {
    let Options {
        os: _,
        cpu: _,
        host: _,
        layout: _,
        import_paths: _,
        package_imports: _,
        preload: _,
        preload_stdlib: _,
        runtime_support: _,
        temporary_storage_size: _,
        array_bounds_check: _,
        null_pointer_check: _,
        arithmetic_overflow_check: _,
        cast_bounds_check: _,
        stack_trace: _,
        debug_info: _,
        long_double: _,
        own_long_double: _,
        msvc: _,
        abi: _,
        bindings: _,
        dead_code: _,
        check_unused_in: _,
        module_entry: _,
        entry_point: _,
        runtime_entry_point: _,
        runtime_initialization: _,
        backtrace_on_crash: _,
        eval_step_limit: _,
        eval_step_flag: _,
        defer_library_bodies: _,
        verify_stored_bodies: _,
        keep_expression_types: _,
        names_without_positions: _,
        unit_store: _,
        unit_cache: _,
        library_state: _,
    } = options;

    FIELDS
}

thread_local! {
    static OPEN: Cell<u64> = const { Cell::new(0) };
}

/// The bit of the option `name`, in `FIELDS` order. Evaluated at compile time by the accessors.
const fn bit(name: &str) -> u64 {
    let mut at = 0;

    while at < FIELDS.len() {
        let (field, _) = FIELDS[at];

        if str_eq(field, name) {
            return 1 << at;
        }

        at += 1;
    }

    panic!("an observed option is classified")
}

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());

    if a.len() != b.len() {
        return false;
    }

    let mut i = 0;

    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }

        i += 1;
    }

    true
}

#[inline(always)]
fn observe(bit: u64) {
    OPEN.with(|open| open.set(open.get() | bit));
}

/// The options read since a frame was entered, as a bit per [`FIELDS`] entry.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Observed(u64);

impl Observed {
    /// The names of the options in the set, in declaration order.
    pub fn names(self) -> Vec<&'static str> {
        FIELDS
            .iter()
            .enumerate()
            .filter(|(i, _)| self.0 >> i & 1 == 1)
            .map(|(_, (name, _))| *name)
            .collect()
    }

    pub fn contains(self, name: &str) -> bool {
        self.0 & bit(name) != 0
    }

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// An open observation frame. Entering saves the reads of the frame it interrupts and starts
/// empty; [`Frame::leave`] returns what was read and restores the outer frame.
#[must_use]
pub struct Frame(u64);

impl Frame {
    pub fn enter() -> Self {
        Self(OPEN.with(|open| open.replace(0)))
    }

    pub fn leave(self) -> Observed {
        Observed(OPEN.with(|open| open.replace(self.0)))
    }
}

macro_rules! by_value {
    ($($name:ident: $ty:ty,)*) => {
        $(
            #[doc = concat!("`", stringify!($name), "`.")]
            #[inline]
            pub fn $name(&self) -> $ty {
                self.$name
            }
        )*
    };
}

macro_rules! observed {
    ($($name:ident: $ty:ty,)*) => {
        $(
            #[doc = concat!("`", stringify!($name), "`. Reading it is recorded in the open frame.")]
            #[inline]
            pub fn $name(&self) -> $ty {
                observe(const { bit(stringify!($name)) });
                self.$name
            }
        )*
    };
}

macro_rules! by_reference {
    ($($name:ident: $ty:ty,)*) => {
        $(
            #[doc = concat!("`", stringify!($name), "`.")]
            #[inline]
            pub fn $name(&self) -> &$ty {
                &self.$name
            }
        )*
    };
}

impl Options {
    by_value! {
        os: TargetOs,
        cpu: TargetCpu,
        layout: DataLayout,
        long_double: Option<WideFloat>,
        own_long_double: bool,
        msvc: bool,
        abi: crate::target::TargetAbi,
        eval_step_limit: Option<u64>,
        eval_step_flag: Option<&'static str>,
        defer_library_bodies: bool,
    }

    observed! {
        runtime_support: bool,
        temporary_storage_size: i64,
        array_bounds_check: bool,
        null_pointer_check: bool,
        arithmetic_overflow_check: u8,
        cast_bounds_check: u8,
        stack_trace: bool,
        debug_info: bool,
        dead_code: DeadCode,
        module_entry: bool,
        runtime_entry_point: bool,
        runtime_initialization: bool,
        backtrace_on_crash: bool,
        keep_expression_types: bool,
    }

    by_reference! {
        import_paths: Vec<PathBuf>,
        package_imports: Vec<PackageImports>,
        bindings: jacket_config::bindings::Roots,
        preload: Option<PathBuf>,
        preload_stdlib: Option<PathBuf>,
    }

    /// `check_unused_in`. Reading it is recorded in the open frame.
    #[inline]
    pub fn check_unused_in(&self) -> Option<&PathBuf> {
        observe(const { bit("check_unused_in") });
        self.check_unused_in.as_ref()
    }

    /// `entry_point`. Reading it is recorded in the open frame.
    #[inline]
    pub fn entry_point(&self) -> &String {
        observe(const { bit("entry_point") });
        &self.entry_point
    }

    /// `host` (`Options::host()` is the constructor of the defaults for this machine).
    #[inline]
    pub fn host_platform(&self) -> HostPlatform {
        observe(const { bit("host") });
        self.host
    }
}
