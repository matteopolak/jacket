//! What a metaprogram's view of this compile needs: the workspace it builds, the records already
//! handed to it, and the counts for its performance report.
use crate::sema::{code_export, perf, typed};

/// What a metaprogram's view of the compile needs.
pub struct MetaState {
    /// Id of the workspace this compiler builds (1: the top-level program).
    pub workspace: i64,
    /// This compiler is the host twin of a cross build: it runs compile-time code on behalf of
    /// the target compiler and neither takes workspace sources nor settles top-level code.
    pub twin: bool,
    /// Syntax trees and types already handed to metaprograms as records.
    pub export: code_export::ExportState,
    /// What checking decided about the syntax it checked (`typed`).
    pub(in crate::sema) typed: typed::TypedTrees,
    /// Counts for the workspace's `PERFORMANCE_REPORT` message (`perf.rs`).
    pub perf: perf::PerfStats,
    /// Why each module would be rerun by a module cache (`cache_report`).
    pub cache: super::CacheLedger,
    /// The symbolic key of each source file, by `FileId` (`symbolic.rs`), made when first asked.
    pub(in crate::sema) file_keys: Vec<Option<u64>>,
    /// The key `instantiate` builds to find an instance, kept between calls: a call that finds
    /// its instance allocates nothing for the probe.
    /// `type_key` of each type asked so far: a type's key never changes, and instance and
    /// declaration keys ask for the same few types over and over.
    pub type_keys: super::HashMap<super::TypeId, u64>,
    /// Symbolic keys are being made that leave out where things are written
    /// (`Compiler::name_functions_without_positions`).
    pub(in crate::sema) without_positions: bool,
    /// The character type debug information shows `string.data` as, and a pointer to it.
    pub(in crate::sema) debug_char: Option<(super::TypeId, super::TypeId)>,
    pub(in crate::sema) instance_key: Vec<super::InstanceKeyValue>,
}

impl Default for MetaState {
    fn default() -> Self {
        Self {
            workspace: crate::build::TOP_LEVEL_WORKSPACE,
            twin: false,
            export: super::code_export::ExportState::default(),
            typed: typed::TypedTrees::default(),
            perf: super::perf::PerfStats::default(),
            cache: super::CacheLedger::default(),
            file_keys: Vec::new(),
            type_keys: super::HashMap::default(),
            without_positions: false,
            debug_char: None,
            instance_key: Vec::new(),
        }
    }
}
