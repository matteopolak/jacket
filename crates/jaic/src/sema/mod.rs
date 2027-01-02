//! Semantic analysis.
//!
//! Resolution is demand-driven: declarations are entered into scopes without
//! being checked, and each entity, struct layout, procedure signature and body
//! is resolved the first time something needs it (recursively, with cycle
//! detection). Conditional top-level code (`#if`, `#insert`) is kept as
//! *pending* scope items that are expanded before a lookup can fall through to
//! an outer scope, so names they declare are never missed.
//!
//! Expression checking lowers directly to IR (`ir::Builder`); constants fold
//! into `Operand::Const`. Compile-time evaluation (`#run`, constant aggregates,
//! global initializers) lowers a thunk procedure and runs it in `interp`.
//!
//! The modules of `crates/jaic/src/sema` cover module loading, declarations, calls and polymorphism, macros, and the end-of-compile checks.
//!
//! Bodies are checked on one thread. Checking them in parallel was measured and not adopted, since the
//! expected gain was 1.1x to 1.3x on type checking; the module cache is the lever for compile time.
//!
//! ## Checker structure
//!
//! ### Compiler state
//!
//! `Compiler` (`mod.rs`) keeps its state in one struct per concern, each in its own file:
//!
//! - `ct` compile-time state (interpreter, top-level `#run`s), `src` files and parse-ahead, `diag` warnings, `epochs` counters that stamp cached failures, `ty` the type table, `ns` modules, scopes and entities, `caches` memoised lookups, `pr` procedures and the body queue, `out` the IR program and pooled constants, `meta` workspace and records, `ed` the editor analysis.
//! - A new field goes in the group it belongs to. Keep groups disjoint so a method can borrow one mutably while reading another. A helper that touches one group is a method on that group.
//!
//! ### Modules and top-level expansion
//!
//! - `load_module` keys a module by path and parameter values. The first `#module_parameters` list is part of the instance key; the second is shared program parameters.
//! - All member lookup goes through `module_lookup` (plain `#import`, `M.name`, `using M;`, re-exports). A new kind of module member goes there.
//! - `expand_all` first expands imports and `#if` items whose condition is a plain constant, so `#add_context` lands before a `#run` lays out the Context. It reruns after each source a metaprogram adds, visiting only unsettled scopes. An `#import` of the library that only brings in names is left waiting until a lookup asks for one of them (`modules/deferred.rs`), so a loaded scope may still hold imports without a module.
//! - `context_type` lays out the Context once: the base members, then every `#add_context` sorted by member name, so the layout depends on which declarations exist, not on load order. Two builds of the same modules (a program and its hot-reload library) agree. A `#add_context` met after compile-time code used the Context is appended by `extend_context`, which keeps earlier offsets and grows the compile-time context in place.
//! - Queue scope items with `push_pending`/`push_import`, never directly.
//! - Import search order: `<importing file dir>/modules`, the importing package's own folders, then `Options::import_paths` (`<main file dir>/modules`, configured and `-I` folders, then the stdlib); see `crates/jaic/src/project.rs`.
//! - An item that fails mid-lowering is retried; if the program fails first, the error carries the deferred item's error as a note.
//!
//! ### Declarations
//!
//! - `#run`, `#assert` and constant initialisers are checked in a thunk scope one level deeper, so a runtime local is an error.
//! - A parameter or result type that mentions an earlier parameter is checked with the parameters in a scratch scope.
//! - Every top-level non-polymorphic struct is laid out at the end (`check_declared_structs`), so `a: Missing;` is reported whether or not the struct is used.
//!
//! ### Calls and polymorphism
//!
//! `calls/` is split by phase: `mod.rs` ranks candidates, `infer.rs` binds `$T`, `baking.rs` builds baked values, `emit.rs` lowers the chosen call.
//!
//! - Implicit conversions are classified once, in `sema/convert/classify.rs`: `classify(from, facts, to)` returns a `Conversion` (or none), whose `cost()` ranks overloads, whose variant `coerce` emits code for, and whose existence `convert_const` and the other callers of `implicit_cost` ask. A new implicit conversion is one variant there.
//! - Overload ties: equal conversion cost prefers non-polymorphic procedures, then more constrained patterns (`*$T` beats `$T`).
//! - `null` binds a type variable only when no other argument does.
//! - Baked variadics (`$types: ..Type`) become one constant `[] T`, deduplicated by contents. Instance keys include a constant view's relocation targets.
//! - `$$x` auto-bakes: a constant argument selects a cached variant.
//! - `type_of(poly_proc)` gives a procedure type for inspection only; a polymorphic struct used as a value is a template, never a layout.
//!
//! ### Operators, macros, loops
//!
//! - `a op= b` calls `operator op=`; `x[i]` tries `operator []`, then `operator *[]`.
//! - Constants in a macro body exist once per expansion. A constant macro argument the macro never writes stays a typed constant so `#if n <= 1` works in recursive macros.
//! - `#insert (break=..., continue=...)` runs the replacement at the insertion site.
//! - `check_for` lowers loops rotated: a range loop tests `it` against the bound before stepping (so a bound at the type's limit cannot wrap); an array loop reloads the count each step.
//!
//! ### Unreachable code
//!
//! The editor fades code that cannot run, and batch compiles warn after `return`, `break` and `continue`. The walk is `sema/reachability.rs`; value knowledge comes from editor facts (`ide/values.rs`, `ide/interval.rs`), so a batch compile decides by jumps alone.
//!
//! - Each integer or bool expression gets an `Interval` from its type, constants and arithmetic. Unknown must stay "no information", never a guess.
//! - Dead: code after an exit, a branch whose condition has one value, an infinite loop's tail. A polymorphic body is walked per instance and shown dead only if dead in all.
//! - `ide/never_returns.rs` finds procedures that never return by fixed point.
//! - In an editor analysis the ruled-out branch is still checked so hover works there; its errors are dropped.
//!
//! ### Constants versus variables
//!
//! Only `::` and `: T :` declarations name constants. A `:=` or `: T =` variable never does, even when its initializer folds.
//!
//! ```jai,ignore
//! G := 4;
//! A :: G;          // error: constant declaration needs a constant value, but `G` is a variable
//! ```
//! - Contexts that need a constant (`#if` conditions, `::` values, initial values of globals, array sizes, enum values, `$` arguments, `#insert` operands) go through `eval_const` in `sema/const_exprs.rs`. Reading a global variable there is an error.
//! - Exempt on purpose: `#run` bodies, `#assert`, `type_of`/`size_of` operands, and address-of (`*G`, `*G.field`).
//! - A new constant context calls `eval_const`, or `eval_const_as` with its own wording. A context that may read variables at compile time uses `eval_const_or_run`. Test: `crates/jaic/tests/cleanroom_variable_constness.rs`.
//!
//! ### Standard-library index
//!
//! `sema/stdlib_index.rs` is a process-wide index of what the standard library's modules declare, so the "import it" help for an unknown name or operator (`sema/suggestions.rs`, its only user) is a lookup instead of parsing the whole library.
//!
//! - `StdlibIndex::shared(fs, stdlib_root)` reuses an index from an earlier compile while it is still current, else builds one. The last one of each library folder is kept, up to four; one from before an edit goes with the last compile that uses it. The stdlib folder comes from `Options::stdlib_root()`.
//! - A compile without a kept index searches instead: `StdlibIndex::search(fs, stdlib_root, wanted)` makes the index for one name or operator. It reads each file once, scans those that contain the name, and lexes for `#import`s only the files that can import one of several modules found. After `MAX_SEARCHES` names the whole index is made. A file system with a `stdlib_epoch` (the language server's) always gets the shared index.
//! - A module's files are its folder's `.jai` files and those of the private modules it re-exports with `using Name :: #import "internal/...";` (`POSIX` and its parts), so the help names the public module for a name a private one declares.
//! - Build: lists modules (`prelude`, `Preload`, `Runtime_Support` excluded), then line-scans each `.jai` file (skipping `tests`, `examples`, `modules`) for top-level declarations, `operator` declarations, and `#import`s used for ranking. A name found by the scan is confirmed by parsing its file once, which decides what is really exported (`#scope_export`, `#scope_module`, top-level `#if`).
//! - Per compile, `StdlibView` drops the preloaded module. `Compiler::imports_declaring*` rank results (project imports first, then stdlib importers, `Extensions/` last) and cap them at `MAX_IMPORTS`.
//! - Only an error that is shown asks: it carries `Data` (`Scope`, `Module`, `Operator`, `Local`), and `Compiler::with_name_suggestion` adds the help when it is rendered. A check drops many errors.
//! - Invalidation: every path the build asked the file system about is recorded with its `FileSystem::stamp` (size and mtime on disk, content hash for virtual and overlay files). The index is reused while all stamps match. A `FileSystem` returning `None` for stamps gets no sharing, so a wrapper should forward `stamp` and include whatever it overlays.
//! - A new fact about modules goes in `add_file`: keep the scan cheap and parse lazily like `file_exports`. Answers stay per module (a union over its files): declarations outside `#scope_file`, names of letters, digits and `_`, operators without blanks or `::`.
//!
//! ### Pending and deferred work
//!
//! - Resolving an undefined `#placeholder` makes dependent items wait and retry at the next settle, since a metaprogram may define it later.
//! - A contextual type probe (`probing_types`) expands macros without running their compile-time code. The procedures such an expansion reaches get a target but no queued body (`ProcInfo::probed_body`); `queue_probed_body` queues it when the program uses the procedure. Otherwise the body of an abandoned expansion's anonymous procedure is checked outside the macro and reports names the expansion would have declared.
//! - `drain_bodies_lenient` lowers what it can before a thunk runs; a body that failed, including one whose compile-time code trapped, is skipped until `lower_epoch` moves, so its `#insert`s do not run again on every call; `drain_bodies` retries failures while any progress is made, then reports the first error.
//! - The parser keeps how a literal was spelled; sema carries it on the constant for messages.
//! - A bare name where an enum is wanted is the member of that enum when no declaration in scope (`using` entries included) has the name. `check_expr` rewrites an identifier checked against an enum type to `.NAME` (`bare_member_expr`); `check_call` does the same for the arguments of a call and `check_binary` for the operands of comparisons and `| & ^`, where overloads or the other operand decide the type. A rewritten expression has the span of the name for both the expression and its member, which `check_inferred_member` reads as "bare": a name that is no member of the type it gets is then an unknown identifier, and the error names an enum that has the member.
//!
//! ## Changing sema
//!
//! - Per-module state goes on `Module`. Anything needed before compile-time code runs belongs in the plain pass of `expand_all`, which must stay free of calls.
//! - New operator forms go next to `try_operator_assign`; `#modify` features in `run_modify_block`; a binary-operator rule in the `check_binary` phase it belongs to.
//! - `StructInfo::fields` is an `Rc<[Field]>`: clone it to walk fields while calling `&mut self` methods.
//! - A new condition form for unreachability needs a rule in both `compute_ainfo` and `IdeFacts::eval` (`ide/values.rs`).
//! - Tests: `tests/compiler/regressions/` (`module-member-resolution.jai`, ...), `tests/spec/` (`modify.jai`) and `tests/corpus/negative/`.
//!
//! ## Related code
//!
//! The parser, `consteval.rs`, `structs.rs`, `interp`, `calls/`.
pub mod value;

mod asm;
mod asm_target;
mod bake;
pub(in crate::sema) mod binary;
mod block_names;
#[cfg(test)]
mod body_failure_tests;
pub mod chunked;
mod described;
#[cfg(test)]
mod view_slot_tests;

/// The note `@Section("name")`: place a variable or procedure in the named linker section.
pub(crate) const SECTION_NOTE: &str = "Section";

/// The note `@Module_Asm` on a string constant: its text is assembled into the module.
pub(crate) const MODULE_ASM_NOTE: &str = "Module_Asm";

/// The note `@Interrupt`: the procedure is entered by the hardware.
pub(crate) const INTERRUPT_NOTE: &str = "Interrupt";

/// The note `@Cold`: the procedure is rarely called, so its code is laid out apart.
pub(crate) const COLD_NOTE: &str = "Cold";

/// The note `@GrowsArray` on a procedure that may reallocate the array it is given.
pub(crate) const GROWS_ARRAY_NOTE: &str = "GrowsArray";

/// The notes the compiler reads itself, by name (the text before any `(`).
pub const COMPILER_NOTES: [&str; 7] = [
    SECTION_NOTE,
    MODULE_ASM_NOTE,
    INTERRUPT_NOTE,
    COLD_NOTE,
    GROWS_ARRAY_NOTE,
    crate::format_string::PRINT_LIKE_NOTE,
    crate::interpolate::NOTE,
];

mod cache_report;
mod callable;
pub(crate) mod calls;
mod cast_shift;
pub mod code_export;
mod compile_time;
mod const_exprs;
mod consteval;
mod convert;
mod debug_info;
mod decl_count_hints;
mod decl_notes;
mod decls;
mod dependencies;
pub mod deprecated;
mod diagnostics;
mod driver;
mod dynamic_specialize;
mod entry_point;
mod enum_hints;
pub(crate) mod enums;
mod epochs;
mod exported_variables;
mod expr;
mod flow;
mod format_check;
mod frames;
mod freeze;
mod host_import;
mod host_twin;
mod import_trace;
mod insert_eval;
pub mod instance_depth;
mod interfaces;
mod interpolate;
mod lambda;
pub(crate) mod lower;
mod lower_node;
mod meta_state;
mod modify;
mod module_asm;
mod module_rank;
mod modules;
mod name_caches;
mod namespace_hints;
mod namespaces;
mod nodes;
mod note_spans;
mod opened_enums;
pub mod options_access;
mod origin;
mod output;
pub mod perf;
mod private_names;
mod proc_state;
pub mod procs;
pub(crate) mod reachability;
mod reachable;
mod run_calls;
mod runtime_config;
mod runtime_info;
pub mod scope;
mod source_state;
mod stdlib_index;
mod stmt;
mod struct_hints;
pub(crate) mod structs;
mod suggestions;
mod symbolic;
mod temporary;
mod trap_report;
mod type_state;
mod typed;
mod typeinfo;
pub mod unit_cache;
pub(crate) mod using;
pub(crate) mod wide;

use std::path::PathBuf;
use std::sync::Arc;

/// The `#asm` instruction table, for editors (`jailsp`).
pub use asm::catalog as asm_catalog;
pub use cache_report::{CacheLedger, Reason, UnitReport};
pub use code_export::{Contents, Modification};
pub use compile_time::CompileTime;
pub use diagnostics::Diagnostics;
pub use driver::ProgramSource;
pub use epochs::Epochs;
pub use import_trace::{FailedAssert, ImportEdge, ImportTrace};

use crate::sema::proc_state::CodeHome;

/// An `#asm` block the program's target cannot hold.
#[derive(Clone, Copy, Debug)]
pub struct OffTargetAsm {
    pub span: crate::source::Span,
    /// Whether it is an `#asm ARM64` block; otherwise it is x86-64.
    pub arm: bool,
}

pub use meta_state::MetaState;
pub use module_rank::{ModuleRanking, Rank, count_importers};
pub use modules::{
    BootstrapModule, FileSystem, Libraries, NativeFs, PackageImports, SharedFs, VirtualFs,
    content_stamp, find_module_in, import_entry,
};
pub use name_caches::NameCaches;
pub use namespaces::Namespaces;
pub use output::Output;
pub use proc_state::ProcState;
pub use scope::{EntityId, ScopeId};
pub use source_state::SourceState;
pub use type_state::TypeState;
pub use value::{ModuleId, ProcId, Value};

use crate::ast;
use crate::diagnostics::{Code, Diagnostic};
use crate::fxhash::{HashMap, HashSet};
use crate::intern::Sym;
use crate::ir;
pub use crate::lang_items::PreludeType;
use crate::source::{FileId, SourcePath, Span};
use crate::target::{TargetCpu, TargetOs};
use crate::types::TypeId;

/// The result of a check: the error is a boxed diagnostic.
pub type Result<T> = std::result::Result<T, Box<Diagnostic>>;

/// A named compile-time argument: a module parameter or a baked procedure argument.
pub type ConstArg = (Sym, Value, TypeId);

/// Returns `Err` with a new diagnostic of `code` at `span`.
pub fn err<T>(code: Code, span: Span, message: impl Into<String>) -> Result<T> {
    Err(Box::new(Diagnostic::new(code, span, message)))
}

/// [`err`] with a `help:` line that says how to fix it.
pub fn err_help<T>(
    code: Code,
    span: Span,
    message: impl Into<String>,
    help: impl Into<String>,
) -> Result<T> {
    Err(Box::new(
        Diagnostic::new(code, span, message).with_help(help),
    ))
}

/// Fails with the stop an editor asked for (see [`crate::interrupt`]) when it did, else `Ok`.
/// The check's result is discarded by whoever asked for the stop.
#[inline]
pub fn check_not_interrupted(span: Span) -> Result<()> {
    if crate::interrupt::should_stop() {
        return err(
            Code::CheckingTimeLimit,
            span,
            "checking stopped for a newer request",
        );
    }

    Ok(())
}

impl Compiler {
    /// Fails when the check should stop: an editor asked for it (see [`crate::interrupt`]) or
    /// the wall-clock limit of the host passed. Asked where the compiler starts a unit of work
    /// (a body, an entity, a file, a scope), so time spent outside the interpreter is bounded
    /// too. Without a limit the host's answer is a constant `false`.
    #[inline]
    pub fn check_not_stopped(&mut self, span: Span) -> Result<()> {
        check_not_interrupted(span)?;

        if self.ct.interp.host.stop_requested() {
            return Err(Box::new(trap_report::stopped(span)));
        }

        Ok(())
    }
}

/// Platform on which this compiler binary executes, independent of output options.
pub fn compiler_host() -> (TargetOs, TargetCpu) {
    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        target_os = "linux",
        target_arch = "wasm32"
    )))]
    compile_error!("compiler host OS has no supported Operating_System_Tag mapping");
    #[cfg(not(any(
        target_arch = "x86_64",
        target_arch = "aarch64",
        target_arch = "x86",
        target_arch = "arm",
        target_arch = "s390x",
        target_arch = "powerpc64",
        target_arch = "wasm32"
    )))]
    compile_error!("compiler host architecture has no TargetCpu mapping");
    let os = if cfg!(target_os = "windows") {
        TargetOs::Windows
    } else if cfg!(target_os = "macos") {
        TargetOs::MacOS
    } else if cfg!(target_arch = "wasm32") {
        TargetOs::Wasm
    } else {
        TargetOs::Linux
    };
    let cpu = if cfg!(target_arch = "aarch64") {
        TargetCpu::Arm64
    } else if cfg!(target_arch = "x86") {
        TargetCpu::X86
    } else if cfg!(target_arch = "arm") {
        TargetCpu::Arm
    } else if cfg!(target_arch = "s390x") {
        TargetCpu::S390x
    } else if cfg!(target_arch = "powerpc64") {
        TargetCpu::PowerPc64
    } else if cfg!(target_arch = "wasm32") {
        TargetCpu::Wasm
    } else {
        TargetCpu::X64
    };

    (os, cpu)
}

/// `Build_Options.dead_code_elimination`: which declarations that nothing the program reaches
/// still get type-checked. Only checking changes; compiled output keeps just what is reachable.
/// See `docs/spec/compile-time/compile-time-execution.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DeadCode {
    /// `.NONE` (`-no_dce`): every declaration and every non-polymorphic body, modules included.
    None,
    /// `.ALL`: only what the program reaches (struct declarations are still laid out).
    All,
    /// `.MODULES_ONLY` (the default): everything declared in the program's own files, and what
    /// that reaches in modules.
    #[default]
    ModulesOnly,
}

/// Bytes of temporary storage a program gets unless `Options::temporary_storage_size` says otherwise.
pub const DEFAULT_TEMPORARY_STORAGE_SIZE: i64 = 32768;

/// Byte capacity reserved by `Build_Options` for target-specific machine settings.
pub const MACHINE_OPTIONS_SIZE: usize = 128;

/// The machine compile-time code runs on, as opposed to the platform the program is built for
/// (`Options::os`, `Options::cpu`, `Options::long_double`). A cross build keeps both: the
/// target compiler describes the program being built, and the host twin (`host_twin.rs`) is made
/// from this description, so everything compile-time code sees (`OS`, `CPU`, type layouts, the
/// libraries it loads) comes from here and never from the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostPlatform {
    pub os: TargetOs,
    pub cpu: TargetCpu,
    /// The host C compiler's `long double` when wider than `float64`; see `long_double_for`.
    pub long_double: Option<crate::wide_float::WideFloat>,
    /// The host's C and C++ toolchain is Microsoft's; see `Options::msvc`.
    pub msvc: bool,
    /// How the host lays out data.
    pub layout: crate::layout::DataLayout,
}

impl HostPlatform {
    /// The platform this compiler binary executes on.
    pub fn native() -> Self {
        let (os, cpu) = compiler_host();

        Self {
            os,
            cpu,
            long_double: long_double_for(os, cpu, cfg!(target_env = "gnu")),
            msvc: cfg!(target_env = "msvc"),
            layout: crate::target::Target::new(os, cpu).data_layout(),
        }
    }
}

/// How one compile is configured: the target, where compile-time code runs, the import folders and the run-time checks to emit.
///
/// [`Options::host`] gives the defaults for the machine the compiler runs on.
#[derive(Clone)]
pub struct Options {
    /// Operating system the program is built for.
    pub os: TargetOs,
    /// Processor the program is built for.
    pub cpu: TargetCpu,
    /// Where compile-time code runs. Always the native platform outside tests, which replace it
    /// to exercise a host that differs from the target on a machine that does not.
    pub host: HostPlatform,
    /// How the target lays out data: set with `os` and `cpu` by `Target::apply`.
    pub layout: crate::layout::DataLayout,
    /// Directories searched by `#import "Name"`, in order.
    pub import_paths: Vec<PathBuf>,
    /// Folders searched only by the files of one package, between their own `modules` folder
    /// and `import_paths`.
    pub package_imports: Vec<PackageImports>,
    /// Bootstrap entry loaded into every program (see `crate::PRELUDE_ENTRIES`).
    pub preload: Option<PathBuf>,
    /// Configured module root, independent of an explicitly selected prelude file.
    pub preload_stdlib: Option<PathBuf>,
    /// A folder of stored unit records (`-dev_unit_store`): a unit found there is declared from
    /// them instead of from source. Nothing checks that the stored unit is still the source's:
    /// it is for measuring, until the store validates what it keeps.
    pub unit_store: Option<PathBuf>,
    /// Units of the standard library kept in memory by the process (see `unit_cache::UnitCache`):
    /// a unit found there is declared from its records instead of from source. It is served only
    /// while the file system names one state of the library (`FileSystem::stdlib_epoch`).
    pub unit_cache: Option<Arc<unit_cache::UnitCache>>,
    /// The state of the library the unit cache's entries are made in and read for, when the file
    /// system does not name one (`unit_cache::disk::library_state` makes it from the files).
    pub library_state: Option<u64>,
    /// Load `Runtime_Support` (entry point, context initialization) for programs.
    pub runtime_support: bool,
    /// Bytes of temporary storage the program gets.
    pub temporary_storage_size: i64,
    /// Emit array bounds checks (`Build_Options.array_bounds_check != .OFF`).
    pub array_bounds_check: bool,
    /// `Build_Options.null_pointer_check`: native code checks pointers before loads and stores.
    pub null_pointer_check: bool,
    /// `Build_Options.arithmetic_overflow_check`: 0 = off, 1 = nonfatal, 2 = fatal.
    pub arithmetic_overflow_check: u8,
    /// `Build_Options.cast_bounds_check`: integer casts whose value does not fit the target.
    /// 0 = off, 1 = nonfatal, 2 = fatal.
    pub cast_bounds_check: u8,
    /// Maintain `context.stack_trace` while the program runs (`Build_Options.stack_trace`).
    pub stack_trace: bool,
    /// Record variables, scopes and types for native debug information
    /// (`Build_Options.emit_debug_info != .NONE`; only `jaic` turns it on).
    pub debug_info: bool,
    /// The target C compiler's `long double` when it is wider than `float64` (`None`: it is
    /// `float64`). Decides what `#jaic_type long_double` names; see `long_double_for`.
    pub long_double: Option<crate::wide_float::WideFloat>,
    /// `long_double` is binary128 but not a `float128`: this compiler runs compile-time code of a
    /// build whose target has another `long double`, which must stay the target's own type
    /// when a result is imported (`host_import.rs`).
    pub own_long_double: bool,
    /// The target's C and C++ toolchain is Microsoft's (Windows, not MinGW): a `#cpp_method`
    /// then returns a struct of any size through a hidden pointer passed after `this`.
    pub msvc: bool,
    /// The C environment a target triple named, which `os` and `cpu` do not tell (musl, the
    /// iOS simulator); see [`Options::target`].
    pub abi: crate::target::TargetAbi,
    /// The builds of the libraries jacket builds for the program's project, per target.
    pub bindings: jacket_config::bindings::Roots,
    /// `Build_Options.dead_code_elimination`.
    pub dead_code: DeadCode,
    /// Modules under this folder are checked like the program's own files: their declarations
    /// are type-checked though nothing uses them (`-check_unused_in`).
    pub check_unused_in: Option<PathBuf>,
    /// The main file is a module's `module.jai`, compiled by itself to check it: its
    /// `#module_parameters` take their defaults instead of being an error.
    pub module_entry: bool,
    /// `Build_Options.entry_point_name`: the procedure the program starts in (`main`).
    pub entry_point: String,
    /// `Build_Options.runtime_support_definitions`: whether `Runtime_Support` defines the
    /// system entry point and the runtime initialization.
    pub runtime_entry_point: bool,
    /// Whether `Runtime_Support` runs the runtime initialization. It takes effect only with `runtime_support`.
    pub runtime_initialization: bool,
    /// `Build_Options.backtrace_on_crash`: `Runtime_Support` installs its crash handler.
    pub backtrace_on_crash: bool,
    /// Basic blocks each top-level compile-time evaluation may run before it traps; `None`
    /// is no limit (a build). Editors and linters set it (`ide::lint_compile`).
    pub eval_step_limit: Option<u64>,
    /// The command-line flag that changes `eval_step_limit`, named in the exhausted-budget
    /// diagnostic's help; `None` where an editor setting does (the language server, `jailint`).
    pub eval_step_flag: Option<&'static str>,
    /// Leave unchecked the bodies of the standard library's non-generic procedures that
    /// nothing observes (`BodyState::Deferred`): an editor sets it, since the answers it gives
    /// never come from them. Whatever needs a body (compile-time code that calls it, the
    /// lints, a library file open in the editor) gets it lowered first. Off for builds.
    pub defer_library_bodies: bool,
    /// Lower a body taken from the unit cache as well and fail when the two differ: a test of
    /// the cache, not for use.
    pub verify_stored_bodies: bool,
    /// Name the functions of a program written as objects by what they are and not where they are
    /// written (`Compiler::name_functions_without_positions`): for a build that keeps objects
    /// from one edit to the next.
    pub names_without_positions: bool,
    /// Record what checking learns about expressions (their types, the procedure each call
    /// runs), for a caller that exports typed code itself (`export_typechecked`). Without it
    /// that is recorded only when the build's sources can ask for it
    /// (`SourceMap::may_export_typed_code`).
    pub keep_expression_types: bool,
}

/// The C `long double` of a target, when wider than `float64`: x87 extended on x86-64 System V
/// and MinGW (`windows_gnu`), binary128 on Linux and bare-metal `AArch64`, wasm32 and Android (both CPUs), plain `double` on Apple
/// arm64 and with the Microsoft toolchain.
pub fn long_double_for(
    os: TargetOs,
    cpu: TargetCpu,
    windows_gnu: bool,
) -> Option<crate::wide_float::WideFloat> {
    use crate::wide_float::WideFloat;

    match (os, cpu) {
        (TargetOs::Windows, TargetCpu::X64) if windows_gnu => Some(WideFloat::X87),
        (TargetOs::Windows, _) => None,
        (TargetOs::MacOS | TargetOs::IOS, TargetCpu::Arm64) => None,
        (TargetOs::Android, TargetCpu::X64 | TargetCpu::Arm64) => Some(WideFloat::Binary128),
        (_, TargetCpu::X64) => Some(WideFloat::X87),
        (TargetOs::Linux | TargetOs::None, TargetCpu::Arm64)
        | (_, TargetCpu::Wasm | TargetCpu::S390x) => Some(WideFloat::Binary128),
        (_, TargetCpu::Arm64 | TargetCpu::Arm | TargetCpu::Avr | TargetCpu::PowerPc64) => None,
        (_, TargetCpu::X86) => Some(WideFloat::X87),
    }
}

#[cfg(test)]
mod long_double_tests {
    use super::{TargetCpu, TargetOs, long_double_for};
    use crate::wide_float::WideFloat;

    /// `sizeof(long double)` per `clang -target <triple>`: 16 (x87) for x86_64-linux-gnu,
    /// x86_64-apple-darwin, x86_64-w64-windows-gnu and (12 bytes) i686-linux-gnu; 16 (binary128) for aarch64-linux-gnu and
    /// wasm32; 8 for arm64-apple-darwin and every Windows MSVC or arm64 triple
    /// (aarch64-pc-windows-msvc and aarch64-pc-windows-gnu included).
    #[test]
    fn formats_follow_the_c_compiler() {
        use TargetCpu::*;
        use TargetOs::{Linux, MacOS, Windows};
        assert_eq!(long_double_for(Linux, X64, true), Some(WideFloat::X87));
        assert_eq!(long_double_for(MacOS, X64, false), Some(WideFloat::X87));
        assert_eq!(long_double_for(Windows, X64, true), Some(WideFloat::X87));
        assert_eq!(long_double_for(Windows, X64, false), None);
        assert_eq!(
            long_double_for(Linux, Arm64, true),
            Some(WideFloat::Binary128)
        );
        assert_eq!(long_double_for(MacOS, Arm64, false), None);
        assert_eq!(long_double_for(Windows, Arm64, false), None);
        assert_eq!(long_double_for(Windows, Arm64, true), None);
        // Android's long double is binary128 on both of its 64-bit CPUs, x86-64 included.
        assert_eq!(
            long_double_for(TargetOs::Android, X64, false),
            Some(WideFloat::Binary128)
        );
        assert_eq!(
            long_double_for(TargetOs::Android, Arm64, false),
            Some(WideFloat::Binary128)
        );
        // aarch64-none-elf follows the generic AAPCS64.
        assert_eq!(
            long_double_for(TargetOs::None, Arm64, false),
            Some(WideFloat::Binary128)
        );
    }
}

impl Options {
    /// The target the program is built for.
    pub fn target(&self) -> crate::target::Target {
        use crate::target::{Target, TargetAbi};

        let mut target = Target::new(self.os, self.cpu);

        match (self.os, self.abi) {
            (TargetOs::Windows, _) if !self.msvc => target.abi = TargetAbi::Gnu,
            (TargetOs::Linux, TargetAbi::Musl) | (TargetOs::IOS, TargetAbi::AppleSimulator) => {
                target.abi = self.abi;
            }
            _ => {}
        }

        target.memory32 = self.os == TargetOs::Wasm && self.layout.pointer_size == 4;

        target
    }

    /// Whether `Runtime_Support` defines the system entry point (`main`): not on a freestanding
    /// target, which has no system to call it, whatever `runtime_support_definitions` says.
    pub fn defines_system_entry_point(&self) -> bool {
        self.runtime_entry_point && self.os != TargetOs::None
    }

    /// Standard-library root for bootstrap layouts and explicitly supplied preload files.
    pub fn stdlib_root(&self) -> Option<&std::path::Path> {
        self.preload_stdlib.as_deref().or_else(|| {
            self.preload
                .as_deref()
                .and_then(crate::stdlib_root_from_preload)
        })
    }

    /// Configure bootstrap selection without deriving module paths from a custom file.
    pub fn set_stdlib(&mut self, fs: &dyn FileSystem, stdlib: &std::path::Path) {
        self.preload = Some(crate::preload_path(fs, stdlib));
        self.preload_stdlib = Some(stdlib.to_path_buf());
    }

    /// Host options for compiling the program whose main file is `main`, the way every tool
    /// sets them up: the module search path in the one order ([`crate::project::import_paths`]),
    /// the standard library `inputs` names and its prelude. The target stays the host's; a tool
    /// that checks for another selects it with `crate::target::select_os_cpu`.
    pub fn for_program(
        fs: &dyn FileSystem,
        main: &std::path::Path,
        inputs: &crate::project::ProgramInputs,
    ) -> Self {
        let mut options = Self::host();
        let main_dir = main.parent().map_or_default(std::path::Path::to_path_buf);

        options.import_paths = crate::project::import_paths(
            &main_dir,
            &inputs.configured,
            &inputs.extra,
            &inputs.stdlib,
        );
        options.package_imports.clone_from(&inputs.packages);
        options.bindings.clone_from(&inputs.bindings);
        options.set_stdlib(fs, &inputs.stdlib);
        options
    }

    /// Compile for an already planned program: its import folders and its library. A prelude
    /// the caller already chose is kept.
    pub fn use_program(&mut self, fs: &dyn FileSystem, program: &crate::project::Program) {
        self.import_paths.clone_from(&program.import_dirs);
        self.package_imports.clone_from(&program.packages);
        self.bindings.clone_from(&program.bindings);

        if self.preload.is_none() {
            self.set_stdlib(fs, &program.stdlib);
        }
    }

    /// Does the program run somewhere other than where compile-time code does?
    pub fn is_cross_build(&self) -> bool {
        (self.os, self.cpu) != (self.host.os, self.host.cpu)
    }

    /// Returns the defaults for building for the machine the compiler runs on, with no import folders and no prelude chosen.
    pub fn host() -> Self {
        let host = HostPlatform::native();
        let (os, cpu) = (host.os, host.cpu);

        Self {
            os,
            cpu,
            layout: host.layout,
            host,
            import_paths: Vec::new(),
            package_imports: Vec::new(),
            preload: None,
            preload_stdlib: None,
            unit_store: None,
            unit_cache: None,
            library_state: None,
            runtime_support: true,
            temporary_storage_size: DEFAULT_TEMPORARY_STORAGE_SIZE,
            array_bounds_check: true,
            null_pointer_check: true,
            arithmetic_overflow_check: 0,
            cast_bounds_check: 2,
            stack_trace: true,
            debug_info: false,
            long_double: long_double_for(os, cpu, cfg!(target_env = "gnu")),
            own_long_double: false,
            msvc: cfg!(target_env = "msvc"),
            abi: crate::target::Target::host_abi(os, cpu),
            bindings: jacket_config::bindings::Roots::default(),
            dead_code: DeadCode::default(),
            check_unused_in: None,
            module_entry: false,
            entry_point: "main".into(),
            runtime_entry_point: true,
            runtime_initialization: true,
            backtrace_on_crash: false,
            eval_step_limit: None,
            eval_step_flag: None,
            defer_library_bodies: false,
            verify_stored_bodies: false,
            names_without_positions: false,
            keep_expression_types: false,
        }
    }
}

/// A loaded source file and its scope.
pub struct FileInfo {
    pub id: FileId,
    pub path: SourcePath,
    pub module: ModuleId,
    pub scope: ScopeId,
}

/// See `Module::using_modules`.
#[derive(Clone)]
pub struct ModuleUsing {
    /// The module being used.
    pub module: ModuleId,
    /// The `using` filter as written, if any.
    pub filter: Option<Arc<ast::UsingFilter>>,
    /// Whether the `using` is at export scope, so importers of the module see it too.
    pub exported: bool,
}

/// A loaded instance of a module: its scope, files and `#module_parameters`.
pub struct Module {
    /// Entry declarations are still being registered (recursive imports may see this instance).
    pub loading: bool,
    /// Where the module was first imported, for errors about its arguments.
    pub argument_span: Span,
    /// Source-list provenance for validating an import before binding its header.
    pub argument_imports: Vec<Arc<ast::Import>>,
    /// Whether the imports in `argument_imports` have been checked against the module parameters.
    pub arguments_validated: bool,
    pub name: String,
    /// Where the module was loaded from; `None` for a module made without a path.
    pub path: Option<PathBuf>,
    /// Names visible module-wide (`#scope_export` and `#scope_module`).
    pub scope: ScopeId,
    /// The `#module_parameters` this instance was imported with, by name.
    pub params: Vec<(Sym, Value, TypeId)>,
    /// Entities of `#module_parameters` (readable as `Module.NAME`).
    pub param_entities: Vec<scope::EntityId>,
    /// How many top-level statements the module has declared so far, a `#load` counted in the
    /// place it stands: the next one's place in the module's source.
    pub statements: u32,
    /// Names of the second `#module_parameters` list: one value for the whole program,
    /// so an import that only sets these joins the existing instance.
    pub program_params: Vec<Sym>,
    /// Header constraints wait for declaration registration and program bindings.
    pub parameter_contracts: Vec<modules::ParameterContract>,
    /// Exported top-level `using global;`: the global's members are visible to importers.
    pub exported_usings: Vec<scope::UsingEntry>,
    /// Import entries (indexes into the module scope's `imports`) of exported
    /// `using Name :: #import "M";` declarations: M's names are members of this module too.
    pub exported_using_imports: Vec<usize>,
    /// Module-scope using imports, also reachable through qualified access.
    pub member_using_imports: Vec<usize>,
    /// Top-level `using M;` naming a module (`I :: #import "I"; using I;`): M's names are
    /// members of this module (`This.name`), filtered as written. Exported ones (at export
    /// scope) also reach importers of this module; `#scope_module` ones only `This.name`.
    pub using_modules: Vec<ModuleUsing>,
    /// The modules this one's files have imported so far, named or not (`resolve_import`).
    pub imported: Vec<ModuleId>,
    /// The module's source files.
    pub files: Vec<FileId>,
}

/// Contents of a constant view's data global: alignment, bytes and relocations.
pub type PackKey = (u64, Vec<u8>, Vec<(u64, ir::RelocTarget, i64)>);

/// Canonical type and value of a compile-time binding used to key polymorphic instances.
/// Identical bits of different types must not share an instance. A constant view keeps its
/// relocations, which `Value`'s equality and hash compare: equal contents share one data global
/// (`const_pack`), so equal lists key one instance. The symbolic hash an instance is named by
/// follows the relocations to what they point at (`Compiler::instance_hash`), never to the
/// numbers of the globals, which a build that takes kept bodies hands out in another order.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InstanceKeyValue {
    ty: TypeId,
    value: Value,
}

impl InstanceKeyValue {
    /// Whether the argument is the type `t`, or of it.
    pub(crate) fn mentions(&self, t: TypeId) -> bool {
        self.ty == t || matches!(self.value, Value::Type(v) if v == t)
    }
}

fn instance_key_value(value: &Value, ty: TypeId) -> InstanceKeyValue {
    InstanceKeyValue {
        ty,
        value: value.clone(),
    }
}

/// A module a metaprogram supplied for an import that found none (`provide_import`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvidedImport {
    /// The importing module and the wanted name, as in the `FAILED_IMPORT` message.
    pub host: String,
    /// The name the importer asked for.
    pub target: String,
    /// How to read `value`.
    pub kind: ProvidedKind,
    /// The module name, path or source text the metaprogram supplied, as `kind` says.
    pub value: String,
}

/// `Provided_Import_Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProvidedKind {
    /// Another module's name.
    ShortName,
    PathToFile,
    PathToDirectory,
    FullText,
}

// A compile is built on one thread and may be read or extended on another (the language server's
// workers hand finished compiles to its main thread), so it must stay `Send`.
const _: fn() = || {
    fn send<T: Send>() {
    }

    send::<Compiler>();
};

/// The state of one compile, split by concern. Checking is demand-driven (see the module docs); each field holds one part of the work.
pub struct Compiler {
    /// What compile-time code has done: the interpreter and the top-level `#run`s and `#assert`s.
    pub ct: CompileTime,
    /// How this compile is configured.
    pub options: Options,
    /// The source files: the file system, loaded texts and parse-ahead workers.
    pub src: SourceState,
    /// Types and what is kept per type: struct declarations, `Type_Info` globals, default values and initializers.
    pub ty: TypeState,
    /// What the compile produces: the IR program, pooled constant data and the output compile-time code printed.
    pub out: Output,
    /// Modules, scopes and entities: what names resolve against.
    pub ns: Namespaces,
    /// Procedures and code bodies, and the queue of bodies waiting to be checked and lowered.
    pub pr: ProcState,
    /// The metaprogram's view of the compile: its workspace and the records already handed to it.
    pub meta: MetaState,
    /// Counters and flags that say how far checking has got.
    pub epochs: Epochs,
    /// Memoised name lookups.
    pub caches: NameCaches,
    /// Debug builds check `namespace_generation` against a full count of scope contents:
    /// the count, the generation and the number of calls at the last check.
    #[cfg(debug_assertions)]
    namespace_check: std::cell::Cell<(usize, u64, u32)>,
    /// What this compile used of `Options::unit_cache`.
    pub unit_uses: unit_cache::UnitUses,
    /// Types whose default values are being evaluated, to find a default that needs itself.
    defaults_building: HashSet<TypeId>,
    /// Those whose initializer procedure was asked for meanwhile, and gets its body after.
    initializers_waiting: HashSet<TypeId>,
    /// Initializers type descriptions name, whose bodies are built at the end of the program.
    initializers_deferred: Vec<TypeId>,
    /// How many `#insert`s the code being checked is inside.
    code_insert_depth: u32,
    /// The `Code` values whose `.type` is being checked, to find one that needs its own.
    codes_being_typed: HashSet<value::CodeId>,
    /// The type of a call held by Code, by where it is written and the scope it is checked in.
    /// `-> code.type` asks for it and `#insert code` checks the call again, so asking afresh
    /// each time would double the work at every level of nested macro calls.
    code_call_types: HashMap<(Span, ScopeId), (Arc<ast::CodeBody>, TypeId)>,
    /// The part of a unit's key that the options fix for the whole compile, written once.
    unit_key_target: std::sync::OnceLock<String>,
    /// The units `fill_unit_cache` could not store, each with why.
    pub unit_gaps: Vec<(std::path::PathBuf, String)>,
    /// Warnings, deferred failures and declaration dependencies.
    pub diag: Diagnostics,
    /// The editor analysis this compile records for, if any (`crate::ide`).
    pub ed: crate::ide::Editor,
    /// The typed-node buffers that no frame is using.
    node_pool: nodes::Pool,
}

/// Names and default values of a procedure type's parameters (defaults evaluate in `scope`).
#[derive(Clone, Debug)]
pub struct ProcTypeParams {
    /// Lexical bodyless declaration, independent of structural procedure type identity.
    pub declaration: Option<Arc<ast::ProcHeader>>,
    /// Each parameter's name, where it is declared (an empty span when nothing declares it).
    pub names: Vec<Option<ast::Ident>>,
    /// One default per parameter, `None` when it has none.
    pub defaults: Vec<Option<ast::Expr>>,
    pub scope: ScopeId,
    /// Lexical headers on declared procedure-valued results.
    pub returns: Vec<Option<Arc<ProcTypeParams>>>,
}

impl Compiler {
    /// Give compile-time code access to the `Compiler` module's workspaces.
    ///
    /// The compiler does not keep `workspaces` alive: the registry owns the compilers of its
    /// workspaces, so the embedder holds it for as long as compile-time code may need it.
    pub fn attach_workspaces(&mut self, workspaces: &crate::build::SharedWorkspaces) {
        let usage = workspaces.borrow().typechecked_use.clone();

        self.src.sources.share_typechecked_use(usage);
        self.ct.interp.link_workspaces(workspaces);
        self.ct.interp.sources = Some(self.src.sources.share());
    }

    /// Let go of what only compile-time code uses: the workspaces (with the records and
    /// syntax trees handed to the metaprogram) and the exporter's state. An editor keeps a
    /// compiler to answer questions long after its metaprograms ran; afterwards compile-time
    /// code that reaches for the `Compiler` module traps.
    pub fn release_build_state(&mut self) {
        self.ct.interp.unlink_workspaces();
        self.meta.export = code_export::ExportState::default();
    }

    /// Close the interpreter for good and drop what only running or emitting the program
    /// needs: the bodies of every procedure lowered so far (keeping their signatures) and the
    /// globals' initial contents (keeping their ids, sizes and names). An editor's compile
    /// answers from its facts once it is checked, and these are tens of MB for a large
    /// program. Code checked later may still lower, but no compile-time code runs again.
    pub fn release_lowered_code(&mut self) {
        // Specialization identities may include constant images that are about to go away.
        self.ide_freeze_polymorphs();
        self.lifetime_release_globals();
        self.out.release_lowered();
        self.ct.interp.release_code();
    }

    /// Creates a compiler that reads sources through `fs`, with the root scope and the built-in declarations set up. The interpreter's step budget is `options.eval_step_limit()`.
    pub fn new(options: Options, fs: SharedFs) -> Self {
        let cross_target = options.is_cross_build();
        let layout = options.layout();
        let mut c = Compiler {
            pr: ProcState::scrambled(crate::knobs::proc_scramble()),
            caches: NameCaches::default(),
            ns: Namespaces::default(),
            ty: TypeState::new(layout),
            src: SourceState::new(fs),
            out: Output::new(cross_target, options.os(), options.cpu()),
            meta: MetaState::default(),
            epochs: Epochs::default(),
            diag: Diagnostics::default(),
            options,
            ed: crate::ide::Editor::default(),
            #[cfg(debug_assertions)]
            namespace_check: std::cell::Cell::new((0, 0, 0)),
            unit_uses: unit_cache::UnitUses::default(),
            defaults_building: HashSet::default(),
            initializers_waiting: HashSet::default(),
            initializers_deferred: Vec::new(),
            code_insert_depth: 0,
            codes_being_typed: HashSet::default(),
            code_call_types: HashMap::default(),
            unit_key_target: std::sync::OnceLock::new(),
            unit_gaps: Vec::new(),
            node_pool: nodes::Pool::default(),
            ct: CompileTime::new(layout),
        };

        if let Some(root) = c.options.stdlib_root() {
            let canonical = c.src.canon(root);

            c.src
                .sources
                .set_library_root([root.to_path_buf(), canonical]);
        }

        c.ct.interp.eval_steps = c.options.eval_step_limit();

        if c.ct.interp.eval_steps.is_none() && crate::interp::profile::run_costs() {
            // Blocks are counted when there is a budget; this one never runs out.
            c.ct.interp.step_budget = Some(u64::MAX);
        }

        c.ns.root_scope = c.new_scope(scope::ScopeKind::Root, None, ModuleId(u32::MAX), None);
        c.declare_builtins();
        c.reserve_empty_code();
        c
    }

    /// `Code` value 0 is the empty code: what `#code,null` and a zero-initialized `Code` hold,
    /// so both are false at run time as they are for `#if`.
    fn reserve_empty_code(&mut self) {
        let null = ast::Expr::new(ast::ExprKind::Null, Span::NONE);
        let body = Arc::new(ast::CodeBody::Null(null));

        self.ct.interp.codes.push(body.clone());
        self.pr.codes.push(body);
        self.pr.code_homes.push(CodeHome::Scope(self.ns.root_scope));
    }

    /// A new `Code` value. The interpreter keeps the body too (`compiler_get_nodes` exports
    /// it from compile-time code).
    /// The scope the names of the `Code` value `code` are looked up in.
    pub(in crate::sema) fn code_scope(&self, code: usize) -> ScopeId {
        self.get_code_scope(code).expect("a code value has a home")
    }

    pub(in crate::sema) fn get_code_scope(&self, code: usize) -> Option<ScopeId> {
        Some(match *self.pr.code_homes.get(code)? {
            CodeHome::Scope(scope) => scope,
            CodeHome::Procedure(p) => self.proc(p).scope,
        })
    }

    /// The procedure the `Code` value `code` is, if `code_of` gave it for one.
    pub(in crate::sema) fn code_procedure(&self, code: usize) -> Option<ProcId> {
        match self.pr.code_homes.get(code)? {
            CodeHome::Procedure(p) => Some(*p),
            CodeHome::Scope(_) => None,
        }
    }

    pub fn add_code(&mut self, body: Arc<ast::CodeBody>, scope: ScopeId) -> value::CodeId {
        if matches!(*body, ast::CodeBody::Null(_)) {
            return value::CodeId(0);
        }

        self.adopt_made_codes();
        // Constant evaluation uses synthetic procedure scopes to hide runtime
        // locals. Quoted code belongs to the lexical scope where it was written,
        // so generated declarations can bind that scope's placeholders.
        let mut scope = scope;

        while let Some(parent) = self.scope(scope).parent {
            if self.ns.thunk_scopes.get(&parent) != Some(&scope) {
                break;
            }

            scope = parent;
        }

        let id = value::CodeId(self.pr.codes.len() as u32);

        self.ct.interp.codes.push(body.clone());
        self.pr.codes.push(body);
        self.pr.code_homes.push(CodeHome::Scope(scope));
        id
    }

    /// Take over the codes compile-time code made (`compiler_get_code`), registering their
    /// text as a source so diagnostics can point into it.
    pub fn adopt_made_codes(&mut self) {
        while self.pr.codes.len() < self.ct.interp.codes.len() {
            let id = self.pr.codes.len();
            let made = self.ct.interp.made_codes.iter().find(|m| m.id == id);
            let from = made.map(|m| m.scope_from);
            let source = made.map(|m| m.source.clone());
            let unscoped =
                from.is_none_or(|f| matches!(&*self.pr.codes[f], ast::CodeBody::Null(_)));

            if unscoped {
                // Names the insertion site lacks come from where the nodes were written.
                let fallbacks = (self.ct.interp.nodes_codes.iter().rev())
                    .filter_map(|&c| self.get_code_scope(c))
                    .take(32)
                    .collect();

                self.pr.unscoped_codes.insert(id, fallbacks);
            }

            // The empty code names no scope (it is the default scope argument): such code
            // belongs to the program's main module.
            let scope = from
                .filter(|&f| f != 0)
                .and_then(|f| self.get_code_scope(f))
                .or_else(|| {
                    self.ns
                        .main_module
                        .map(|m| self.ns.modules[m.0 as usize].scope)
                })
                .unwrap_or(self.ns.root_scope);

            if let Some(source) = source {
                let file = self.src.sources.add(
                    SourcePath::virtual_source(format!("compiler_get_code {id}")),
                    source,
                );

                ast::relocate::relocate_code(Arc::make_mut(&mut self.ct.interp.codes[id]), file);
            }

            let body = self.ct.interp.codes[id].clone();

            self.pr.codes.push(body);
            self.pr.code_homes.push(CodeHome::Scope(scope));
        }
    }

    /// The scope an inserted `code` resolves its names in, inserted at `site`: its own, or
    /// for code `compiler_get_code` made without one, the site (falling back on the
    /// scopes its nodes came from).
    pub fn code_scope_at(&mut self, code: value::CodeId, site: ScopeId) -> ScopeId {
        match self.pr.unscoped_codes.get(&(code.0 as usize)) {
            Some(fallbacks) if fallbacks.is_empty() => site,
            Some(fallbacks) => {
                let fallbacks = fallbacks.clone();
                let scope = self.new_hidden_scope(site);

                self.ns.scopes[scope.0 as usize].fallbacks = fallbacks;
                scope
            }
            None => self.code_scope(code.0 as usize),
        }
    }

    /// Record a warning, once per place and message (polymorphic instances check the same
    /// source again).
    pub fn warn(&mut self, d: Diagnostic) {
        if !self
            .diag
            .warnings
            .iter()
            .any(|w| w.span == d.span && w.message == d.message)
        {
            self.diag.warnings.push(d);
        }
    }

    /// Record a rejected construct that the checker can read past: the
    /// compile carries on, so one run reports every such construct, and `finish_program` fails
    /// with the first (`fail_on_rejections`). Once per place and message, like `warn`.
    pub fn reject(&mut self, d: Diagnostic) {
        debug_assert_eq!(d.severity, crate::diagnostics::Severity::Error);
        self.warn(d);
    }

    /// `d` as text for the user, with a "did you mean" help line where one applies.
    pub fn render(&self, d: &Diagnostic) -> String {
        let d = self.with_insert_site(d);

        match self.with_name_suggestion(&d) {
            Some(d) => d.render(&self.src.sources),
            None => d.render(&self.src.sources),
        }
    }

    /// `d`, with a note at the `#insert` that produced the text it points into: the text of an
    /// inserted string has no place in a file of its own.
    fn with_insert_site(&self, d: &Diagnostic) -> Diagnostic {
        let site = self.insert_origin(d.span);

        if site.file == d.span.file
            || site == Span::NONE
            || d.notes.iter().any(|(at, _)| *at == site)
        {
            return d.clone();
        }

        d.clone()
            .with_note(site, "this text is produced by the `#insert` here")
    }
}

#[cfg(test)]
mod state_groups {
    use std::path::Path;

    /// The groups of `Compiler` state and the file each is declared in.
    const GROUPS: [(&str, &str); 10] = [
        ("CompileTime", "compile_time.rs"),
        ("SourceState", "source_state.rs"),
        ("TypeState", "type_state.rs"),
        ("Namespaces", "namespaces.rs"),
        ("NameCaches", "name_caches.rs"),
        ("ProcState", "proc_state.rs"),
        ("Output", "output.rs"),
        ("MetaState", "meta_state.rs"),
        ("Diagnostics", "diagnostics.rs"),
        ("Epochs", "epochs.rs"),
    ];

    /// Whether `line` contains `pat` not preceded by an identifier character.
    fn names(line: &str, pat: &str) -> bool {
        line.match_indices(pat).any(|(i, _)| {
            !line[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    }

    fn visit(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();

            if path.is_dir() {
                visit(&path, found);
                continue;
            }

            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }

            let rel = path.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap();
            let text = std::fs::read_to_string(&path).unwrap();

            for (group, own) in GROUPS {
                if rel.ends_with("src/sema/mod.rs")
                    || rel.ends_with(Path::new("src/sema").join(own))
                {
                    continue;
                }

                for (n, line) in text.lines().enumerate() {
                    let line = line.trim_start();
                    let builds = names(line, &format!("{group}::new("))
                        || names(line, &format!("{group}::default()"))
                        || (names(line, &format!("{group} {{"))
                            && !line.starts_with("impl")
                            && !line.contains("struct ")
                            && !line.contains("enum "));

                    if builds {
                        found.push(format!("{}:{}: {line}", rel.display(), n + 1));
                    }
                }
            }
        }
    }

    /// Only `Compiler::new` builds the state groups, so each starts in one known state and a
    /// reset is a method on its group rather than a fresh value made somewhere else.
    #[test]
    fn only_compiler_new_builds_state_groups() {
        let mut found = Vec::new();

        visit(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        assert!(
            found.is_empty(),
            "state groups built outside sema/mod.rs:\n{}",
            found.join("\n")
        );
    }
}
