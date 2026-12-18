//! What a meaning rule reports, before the level and suppressions are applied.
use crate::lints::Fix;

#[derive(Clone, Debug, Default)]
pub struct Finding {
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub label: Option<String>,
    pub help: Option<String>,
    pub fix: Option<Fix>,
    /// Changes an editor offers beside `fix` (see `Lint::alternatives`).
    pub alternatives: Vec<Fix>,
}
