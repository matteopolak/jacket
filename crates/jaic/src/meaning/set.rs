//! Which meaning rules a compile runs. A rule that is allowed makes the compile do none of its
//! work: no use marks are recorded for it and its check is never started.
use super::rules::RULES;
use crate::diagnostics::Levels;
use crate::lints::{LintInfo, lint};

/// The meaning rules that are on for a compile.
#[derive(Clone, Debug, Default)]
pub struct LintSet {
    on: Vec<&'static LintInfo>,
}

impl LintSet {
    /// No rule: the compile does no lint work.
    pub fn none() -> Self {
        Self::default()
    }

    /// The rules named (each a registered rule that `jaic` owns).
    pub fn of(names: &[&str]) -> Self {
        Self {
            on: names
                .iter()
                .filter(|n| RULES.iter().any(|r| r.name == **n))
                .filter_map(|n| lint(n))
                .collect(),
        }
    }

    /// The rules the levels leave on. A rule that `[[lint.overrides]]` can raise for some file
    /// counts as on.
    pub fn from_levels(levels: &Levels) -> Self {
        Self {
            on: RULES
                .iter()
                .filter_map(|r| lint(r.name))
                .filter(|info| levels.is_on_somewhere(info))
                .collect(),
        }
    }

    /// The rules one compiler can judge by itself, for a workspace a metaprogram builds. The
    /// code that reads a workspace's notes runs in the metaprogram's own compiler, so a rule
    /// about which notes were read is left to `jailint`, which shares the reads.
    #[must_use]
    pub fn for_one_workspace(mut self) -> Self {
        self.on.retain(|i| !super::rules::needs_note_marks(i.name));
        self
    }

    pub fn rules(&self) -> &[&'static LintInfo] {
        &self.on
    }

    pub fn wants(&self, name: &str) -> bool {
        self.on.iter().any(|i| i.name == name)
    }

    /// Some rule reads the compiler's record of which names were used.
    pub fn wants_use_marks(&self) -> bool {
        self.on
            .iter()
            .any(|i| super::rules::needs_use_marks(i.name))
    }

    /// Some rule reads the calls to `@UseResult` procedures.
    pub fn wants_call_marks(&self) -> bool {
        self.on
            .iter()
            .any(|i| super::rules::needs_call_marks(i.name))
    }

    /// Some rule reads what each use of a name names.
    pub fn wants_reach(&self) -> bool {
        self.on.iter().any(|i| super::rules::needs_reach(i.name))
    }

    /// Some rule reads which notes compile-time code read.
    pub fn wants_note_marks(&self) -> bool {
        self.on
            .iter()
            .any(|i| super::rules::needs_note_marks(i.name))
    }

    /// Some rule is on, so the files the program loads are kept for it to read.
    pub fn wants_any(&self) -> bool {
        !self.on.is_empty()
    }
}
