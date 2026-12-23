//! Workspaces: the compiler side of the `Compiler` module.
//!
//! A metaprogram creates workspaces, adds files and strings to them, sets
//! their build options and (optionally) intercepts their compiler messages.
//! Each workspace is compiled by a separate [`Compiler`] sharing the file
//! system; its output (executable, library, object) is written by the
//! embedder's [`OutputBackend`] (LLVM in `jaic-cli`, none in the browser).
//!
//! Jai code reaches it through the public `Compiler` procedures, bound to the engine
//! by their declarations ([`public_api`]), and the three `__jaic_syntax_*` primitives
//! ([`MetaOp`]) behind the stdlib's `Code_Node` helpers.
use crate::builtin_keys::SyntaxKey;
use crate::interp::{Interp, Trap};
use crate::sema::{ProgramSource, ProvidedImport};

mod calls;
mod drive;
mod engine;
mod meta_op;
mod option_snapshot;
mod output;
mod plugin_program;
pub mod profile;
pub(crate) mod public_api;
mod registry;
mod settings;
mod state;

pub use plugin_program::{PluginImport, PluginProgram, plugin_metaprogram};

pub use self::calls::call;
use self::drive::step;
pub use self::meta_op::{LANGUAGE_VERSION, MetaOp, TOP_LEVEL_WORKSPACE, compiler_version};
use self::option_snapshot::Snapshot;
pub use self::output::{check_not_a_source, finish_all, hand_over_kept, report_executable};
pub use self::registry::{
    SETTINGS_PRELUDE, WASI_RUNTIME_IMPORT, WEB_RUNTIME_IMPORT, dead_code_setting,
    entry_point_setting, import_rules, processor_setting, take_live_requests, take_own_sources,
    wants_wasi_runtime, wasi_runtime_import,
};
pub(crate) use self::registry::{host_provider, runtime_storage_setting};
pub use self::settings::{
    BuildEnv, BuildSettings, LinkObjects, OutputBackend, ReportSeverity, ReportSink, Reported,
    UnwrittenOutputHint, WorkspaceObserver,
};
use self::state::{DataSegment, Stage, Workspace};
pub use self::state::{
    EVENT_COMPLETE, EVENT_DEBUG_DUMP, EVENT_ERROR, EVENT_FAILED_IMPORT, EVENT_FILE, EVENT_IMPORT,
    EVENT_PERFORMANCE_REPORT, EVENT_PHASE, EVENT_TYPECHECKED, Event, SharedWorkspaces, Workspaces,
};
pub use crate::builtin_keys::OutputType;
