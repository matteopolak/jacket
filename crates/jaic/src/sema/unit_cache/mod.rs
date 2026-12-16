//! The module cache's units: the records a unit exports and what writes them
//! ([module cache](../../../../../docs/compiler/module-cache.md)).
mod export;
mod import;
pub mod records;

pub use export::{ExportError, export_unit};
