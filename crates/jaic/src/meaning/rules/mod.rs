//! The rules `jaic` owns because they read what the checker recorded.
use super::{Finding, Site, State};

pub mod unknown_allow;
pub mod unreachable_declaration;
pub mod unused_import;
pub mod unused_note;
pub mod unused_parameter;
pub mod unused_private_declaration;
pub mod unused_result;
pub mod unused_variable;

/// What a rule needs of the compile before it can judge a file.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// The compiler's record of which names were used.
    UseMarks,
    /// Nothing but the file, when its text holds `marker`: a file without it is not read.
    Text(&'static str),
    /// Which notes the compile-time code of the compile read, for a file that writes a note.
    Notes,
    /// Which imports a lookup went through, for a file that has an import none did.
    Imports,
    /// Nothing but the file, when it writes a suppression (`jailint`): a file without one is not
    /// read.
    Suppressions,
    /// The calls to `@UseResult` procedures the compile checked, for a file with one.
    Calls,
    /// What each use names, recorded as the compile runs, for a file with a declaration the
    /// program never reaches.
    Reach,
}

/// A rule: its name, what it needs, and its check over one file.
pub struct Rule {
    pub name: &'static str,
    pub needs: Needs,
    pub check: fn(&Site, &State, &mut Vec<Finding>),
}

/// Every rule of this kind, by name.
pub const RULES: &[Rule] = &[
    Rule {
        name: "unknown_allow",
        needs: Needs::Suppressions,
        check: unknown_allow::check,
    },
    Rule {
        name: "unreachable_declaration",
        needs: Needs::Reach,
        check: unreachable_declaration::check,
    },
    Rule {
        name: "unused_import",
        needs: Needs::Imports,
        check: unused_import::check,
    },
    Rule {
        name: "unused_note",
        needs: Needs::Notes,
        check: unused_note::check,
    },
    Rule {
        name: "unused_parameter",
        needs: Needs::UseMarks,
        check: unused_parameter::check,
    },
    Rule {
        name: "unused_private_declaration",
        needs: Needs::Text("#scope_file"),
        check: unused_private_declaration::check,
    },
    Rule {
        name: "unused_result",
        needs: Needs::Calls,
        check: unused_result::check,
    },
    // Judged by the engine, which sees every other rule's findings and which suppressions
    // covered them.
    Rule {
        name: "unused_suppression",
        needs: Needs::Suppressions,
        check: |_, _, _| {},
    },
    Rule {
        name: "unused_variable",
        needs: Needs::UseMarks,
        check: unused_variable::check,
    },
];

/// Whether the rule needs the compile to watch the notes compile-time code reads.
pub fn needs_note_marks(name: &str) -> bool {
    RULES
        .iter()
        .any(|r| r.name == name && r.needs == Needs::Notes)
}

/// Whether the rule needs the compiler's record of which names were used.
pub fn needs_use_marks(name: &str) -> bool {
    RULES
        .iter()
        .any(|r| r.name == name && matches!(r.needs, Needs::UseMarks | Needs::Imports))
}

/// Whether the rule needs the compile to keep the calls to `@UseResult` procedures.
pub fn needs_call_marks(name: &str) -> bool {
    RULES
        .iter()
        .any(|r| r.name == name && r.needs == Needs::Calls)
}

/// Whether the rule needs the compile to record what each use names.
pub fn needs_reach(name: &str) -> bool {
    RULES
        .iter()
        .any(|r| r.name == name && r.needs == Needs::Reach)
}
