//! The body of a [`ProcLit`], which the parser may leave to be parsed on first use.
use super::{Arc, Block, ParsedLeniency, ProcHeader, ProcLit, Span};

/// The body of a [`ProcLit`]: absent, parsed, or parsed on first use.
#[derive(Clone)]
pub(super) enum ProcBody {
    /// Foreign, `#compiler`, `#intrinsic` and `#elsewhere` declarations.
    Absent,
    Parsed(Block),
    Deferred(crate::parser::DeferredBody),
}

/// Shows the body as `ProcLit::body` reads it, parsing a deferred one, so a tree prints the
/// same however its bodies were parsed.
impl std::fmt::Debug for ProcBody {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProcBody::Absent => f.write_str("None"),
            ProcBody::Parsed(block) => f.debug_tuple("Some").field(block).finish(),
            ProcBody::Deferred(deferred) => {
                let parsed = deferred.parsed();

                match &parsed.error {
                    Some(error) => f.debug_tuple("Err").field(error).finish(),
                    None => f.debug_tuple("Some").field(&parsed.block).finish(),
                }
            }
        }
    }
}

/// Two bodies are equal when they read the same, parsing a deferred one: both absent, the same
/// block, or the same syntax error. Two deferred bodies of the same text, place and state read the same
/// and are not parsed. Compared by [`crate::parser::same_ranges`] (`!read_deferred`), two deferred
/// bodies are equal when they are in the same place and state, and nothing is parsed.
impl structeq::StructEq<crate::parser::Compare> for ProcBody {
    fn struct_eq(&self, other: &Self, cx: &crate::parser::Compare) -> bool {
        fn error(body: &ProcBody) -> Option<&crate::diagnostics::Diagnostic> {
            match body {
                ProcBody::Deferred(deferred) => deferred.parsed().error.as_deref(),
                _ => None,
            }
        }

        fn block(body: &ProcBody) -> Option<&Block> {
            match body {
                ProcBody::Absent => None,
                ProcBody::Parsed(block) => Some(block),
                ProcBody::Deferred(deferred) => Some(&deferred.parsed().block),
            }
        }

        if let (ProcBody::Deferred(a), ProcBody::Deferred(b)) = (self, other)
            && a.reads_as(b)
        {
            return true;
        }

        if !cx.read_deferred {
            match (self, other) {
                (ProcBody::Deferred(a), ProcBody::Deferred(b)) => return a.parts() == b.parts(),
                (ProcBody::Deferred(_), _) | (_, ProcBody::Deferred(_)) => return false,
                _ => {}
            }
        }

        match (error(self), error(other)) {
            (None, None) => block(self).struct_eq(&block(other), cx),
            (Some(a), Some(b)) => a.struct_eq(b, cx),
            _ => false,
        }
    }
}

/// What parsing a deferred body on first use found besides the block: a syntax error, and the
/// constructs read leniently (as [`File::lenient`] lists them for the rest of the file). Both
/// are empty for a body parsed with its file.
#[derive(Clone, Copy, Debug, Default)]
pub struct BodyFindings<'a> {
    pub error: Option<&'a crate::diagnostics::Diagnostic>,
    pub lenient: &'a [ParsedLeniency],
}

impl ProcLit {
    /// A procedure literal with `body`; `None` for one declared without a body.
    #[must_use]
    pub fn new(header: Arc<ProcHeader>, body: Option<Block>) -> Self {
        Self {
            header,
            body: body.map_or(ProcBody::Absent, ProcBody::Parsed),
        }
    }

    /// This procedure with another header, its body kept as it is (a deferred one still
    /// deferred).
    #[must_use]
    pub fn with_header(&self, header: Arc<ProcHeader>) -> Self {
        Self {
            header,
            body: self.body.clone(),
        }
    }

    pub(crate) fn deferred(header: Arc<ProcHeader>, body: crate::parser::DeferredBody) -> Self {
        Self {
            header,
            body: ProcBody::Deferred(body),
        }
    }

    /// Whether the procedure has a body: `false` for foreign, `#compiler`, `#intrinsic` and
    /// `#elsewhere` declarations. Never parses a deferred body.
    #[must_use]
    pub fn has_body(&self) -> bool {
        !matches!(self.body, ProcBody::Absent)
    }

    /// The body, parsed now if the parser deferred it. A deferred body that fails to parse
    /// reads as empty, and [`ProcLit::body_findings`] holds the error.
    ///
    /// ```
    /// use jaic_syntax::ast::{ExprKind, StmtKind};
    /// use jaic_syntax::{parser::parse_file, source::FileId};
    ///
    /// let file = parse_file(FileId(0), "f :: () { return; }").unwrap();
    /// let StmtKind::Decl(decl) = &file.stmts[0].kind else {
    ///     unreachable!()
    /// };
    /// let Some(ExprKind::Proc(lit)) = decl.value.get().map(|v| &v.kind) else {
    ///     unreachable!()
    /// };
    ///
    /// assert_eq!(lit.body().unwrap().stmts.len(), 1);
    /// ```
    #[must_use]
    pub fn body(&self) -> Option<&Block> {
        match &self.body {
            ProcBody::Absent => None,
            ProcBody::Parsed(block) => Some(block),
            ProcBody::Deferred(deferred) => Some(&deferred.parsed().block),
        }
    }

    /// The body for editing, parsed now if the parser deferred it.
    pub fn body_mut(&mut self) -> Option<&mut Block> {
        match &mut self.body {
            ProcBody::Absent => None,
            ProcBody::Parsed(block) => Some(block),
            ProcBody::Deferred(deferred) => Some(&mut deferred.parsed_mut().block),
        }
    }

    /// The body's span, from `{` to `}`. Never parses a deferred body.
    #[must_use]
    pub fn body_span(&self) -> Option<Span> {
        match &self.body {
            ProcBody::Absent => None,
            ProcBody::Parsed(block) => Some(block.span),
            ProcBody::Deferred(deferred) => Some(deferred.span()),
        }
    }

    /// Whether the body is still waiting to be parsed.
    #[must_use]
    pub fn body_pending(&self) -> bool {
        matches!(&self.body, ProcBody::Deferred(deferred) if !deferred.is_parsed())
    }

    /// What parsing a deferred body found; parses it now if it has not been.
    #[must_use]
    pub fn body_findings(&self) -> BodyFindings<'_> {
        match &self.body {
            ProcBody::Deferred(deferred) => {
                let parsed = deferred.parsed();

                BodyFindings {
                    error: parsed.error.as_deref(),
                    lenient: &parsed.lenient,
                }
            }
            _ => BodyFindings::default(),
        }
    }

    /// The deferred body still waiting to be parsed, if that is what the body is.
    pub(crate) fn pending_body(&self) -> Option<&crate::parser::DeferredBody> {
        match &self.body {
            ProcBody::Deferred(deferred) if !deferred.is_parsed() => Some(deferred),
            _ => None,
        }
    }
}
