//! The module cache's units: the records a unit exports and what writes them
//! ([module cache](../../../../../docs/maintainers/compiler/module-cache.md)).
mod bodies;
pub mod codec;
mod debug;
pub mod disk;
mod export;
mod import;
mod marks;
mod memory;
mod names;
mod params;
mod program_files;
mod runs;
mod slots;
pub(in crate::sema) use export::relative_to;
pub(in crate::sema) use import::Replay;
pub mod records;

pub(in crate::sema) use bodies::EffectLog;
pub use bodies::{FileRef, GlobalRef, InstArg, NameRef, ProcRef, StoredBody, SymArg, SymType};
pub use debug::{StoredDebug, StoredVar};
pub use export::{
    ExportError, LoadedUnit, export_unit, export_unit_with, loaded_units, reexport_unit,
};
pub(in crate::sema) use marks::MarkIndex;
pub use marks::{MarkEntity, MarkImport, MarkLocal, MarkSpan, StoredMarks};
pub use memory::{CacheStats, Lookup, UnitCache, UnitKey, UnitUses};
pub(in crate::sema) use program_files::FileKeys as ProgramFileKeys;
pub(in crate::sema) use runs::{ModifySlot, RunSlot};
pub use runs::{RunSnapshot, StoredModify, StoredValue};
pub(in crate::sema) use slots::BodySlot;

/// The file of the unit whose path (as `UnitRef::path` writes it) is `unit` and whose parameters
/// are `params`, in the store `dir`.
pub fn store_file(
    dir: &std::path::Path,
    unit: &str,
    params: &[(String, records::SymValue)],
) -> std::path::PathBuf {
    let mut name = unit.replace(['/', '\\'], "__");

    for (param, value) in params {
        let text = match value {
            records::SymValue::Bool(v) => v.to_string(),
            records::SymValue::Int(v) => v.to_string(),
            records::SymValue::String(v) => {
                String::from_utf8_lossy(v).replace(|c: char| !c.is_alphanumeric(), "_")
            }
            _ => String::new(),
        };

        name.push_str(&format!("({param}={text})"));
    }

    dir.join(format!("{name}.unit"))
}

/// The parameters the compiler loads `Runtime_Support` with under `options`: part of that
/// unit's key.
pub fn runtime_support_params(
    options: &super::Options,
) -> Vec<(
    crate::intern::Sym,
    crate::sema::value::Value,
    crate::types::TypeId,
)> {
    super::driver::runtime_support_params(options)
}
