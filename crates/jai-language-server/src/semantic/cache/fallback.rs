//! Why an edit was not made as a declaration replacement in a kept compile, so the program was
//! checked again instead. The check again is the defined path for those edits; the counts say
//! which reason an edit took it for.
use jaic::ide::DeclarationRefused;

/// The reason a kept compile did not take an edit as the replacement of top-level declarations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationFallback {
    /// The edit is not one change in one open file whose text the compile still has: several
    /// files differ, a metaprogram that loaded the file may have built the program from its
    /// text, or too many parts were replaced since the program was checked.
    Placement,
    /// The file has no declaration to take.
    NoDeclarations,
    /// The edit lies between declarations and is white space, a comment, or text that takes
    /// nothing out of the file.
    BesideDeclarations,
    /// Compile-time code failed in the kept compile (`Analysis::ran_failed`), so what it would
    /// do with the edited text is not known.
    CompileTimeCodeFailed,
    /// See `DeclarationRefused::NotRecorded`.
    NotRecorded,
    /// See `DeclarationRefused::NotADeclaration`.
    NotADeclaration,
    /// See `DeclarationRefused::NoSuchDeclaration`.
    NoSuchDeclaration,
    /// See `DeclarationRefused::Syntax`.
    Syntax,
    /// See `DeclarationRefused::SharedTree`.
    SharedTree,
    /// See `DeclarationRefused::NeedsCompileTime`.
    NeedsCompileTime,
    /// See `DeclarationRefused::RanAtCompileTime`.
    RanAtCompileTime,
    /// See `DeclarationRefused::DependentRanAtCompileTime`.
    DependentRanAtCompileTime,
    /// See `DeclarationRefused::Unresolved`.
    Unresolved,
    /// See `DeclarationRefused::Duplicate`.
    Duplicate,
    /// See `DeclarationRefused::ReadByMetaprogram`.
    ReadByMetaprogram,
    /// See `DeclarationRefused::Operator`.
    Operator,
    /// See `DeclarationRefused::EntryPoint`.
    EntryPoint,
    /// See `DeclarationRefused::FailedBodies`.
    FailedBodies,
    /// See `DeclarationRefused::RunsCode`.
    RunsCode,
    /// See `DeclarationRefused::Type`.
    Type,
    /// See `DeclarationRefused::Macro`.
    Macro,
    /// See `DeclarationRefused::ReadByDirective`.
    ReadByDirective,
    /// See `DeclarationRefused::Instances`.
    Instances,
}

impl DeclarationFallback {
    /// Every reason, in the order of the counts.
    pub const ALL: [Self; 23] = [
        Self::Placement,
        Self::NoDeclarations,
        Self::BesideDeclarations,
        Self::CompileTimeCodeFailed,
        Self::NotRecorded,
        Self::NotADeclaration,
        Self::NoSuchDeclaration,
        Self::Syntax,
        Self::SharedTree,
        Self::NeedsCompileTime,
        Self::RanAtCompileTime,
        Self::DependentRanAtCompileTime,
        Self::Unresolved,
        Self::Duplicate,
        Self::ReadByMetaprogram,
        Self::Operator,
        Self::EntryPoint,
        Self::FailedBodies,
        Self::RunsCode,
        Self::Type,
        Self::Macro,
        Self::ReadByDirective,
        Self::Instances,
    ];

    /// The reason's name in `jai/stats`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Placement => "placement",
            Self::NoDeclarations => "noDeclarations",
            Self::BesideDeclarations => "besideDeclarations",
            Self::CompileTimeCodeFailed => "compileTimeCodeFailed",
            Self::NotRecorded => "notRecorded",
            Self::NotADeclaration => "notADeclaration",
            Self::NoSuchDeclaration => "noSuchDeclaration",
            Self::Syntax => "syntax",
            Self::SharedTree => "sharedTree",
            Self::NeedsCompileTime => "needsCompileTime",
            Self::RanAtCompileTime => "ranAtCompileTime",
            Self::DependentRanAtCompileTime => "dependentRanAtCompileTime",
            Self::Unresolved => "unresolved",
            Self::Duplicate => "duplicate",
            Self::ReadByMetaprogram => "readByMetaprogram",
            Self::Operator => "operator",
            Self::EntryPoint => "entryPoint",
            Self::FailedBodies => "failedBodies",
            Self::RunsCode => "runsCode",
            Self::Type => "type",
            Self::Macro => "macro",
            Self::ReadByDirective => "readByDirective",
            Self::Instances => "instances",
        }
    }
}

impl From<DeclarationRefused> for DeclarationFallback {
    fn from(refused: DeclarationRefused) -> Self {
        match refused {
            DeclarationRefused::NotRecorded => Self::NotRecorded,
            DeclarationRefused::NotADeclaration => Self::NotADeclaration,
            DeclarationRefused::NoSuchDeclaration => Self::NoSuchDeclaration,
            DeclarationRefused::Syntax => Self::Syntax,
            DeclarationRefused::SharedTree => Self::SharedTree,
            DeclarationRefused::NeedsCompileTime => Self::NeedsCompileTime,
            DeclarationRefused::RanAtCompileTime => Self::RanAtCompileTime,
            DeclarationRefused::DependentRanAtCompileTime => Self::DependentRanAtCompileTime,
            DeclarationRefused::Unresolved => Self::Unresolved,
            DeclarationRefused::Duplicate => Self::Duplicate,
            DeclarationRefused::ReadByMetaprogram => Self::ReadByMetaprogram,
            DeclarationRefused::Operator => Self::Operator,
            DeclarationRefused::EntryPoint => Self::EntryPoint,
            DeclarationRefused::FailedBodies => Self::FailedBodies,
            DeclarationRefused::RunsCode => Self::RunsCode,
            DeclarationRefused::Type => Self::Type,
            DeclarationRefused::Macro => Self::Macro,
            DeclarationRefused::ReadByDirective => Self::ReadByDirective,
            DeclarationRefused::Instances => Self::Instances,
        }
    }
}

/// How many edits fell back to checking the program, by reason.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DeclarationFallbacks([usize; DeclarationFallback::ALL.len()]);

impl DeclarationFallbacks {
    /// Edits that fell back for `reason`.
    pub fn count(&self, reason: DeclarationFallback) -> usize {
        self.0[reason as usize]
    }

    /// Edits that fell back for any reason.
    pub fn total(&self) -> usize {
        self.0.iter().sum()
    }

    /// The reasons that happened, with their counts.
    pub fn seen(&self) -> impl Iterator<Item = (DeclarationFallback, usize)> + '_ {
        DeclarationFallback::ALL
            .into_iter()
            .map(|reason| (reason, self.count(reason)))
            .filter(|(_, count)| *count > 0)
    }

    pub(super) fn note(&mut self, reason: DeclarationFallback) {
        self.0[reason as usize] += 1;
    }
}
