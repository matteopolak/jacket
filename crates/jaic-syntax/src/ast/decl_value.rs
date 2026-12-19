//! The value of a [`Decl`](super::Decl), which the parser may leave to be parsed on first use.
use super::{BodyFindings, Expr, Span};

/// The value of a declaration: `None` to default-initialize, `Some(Uninit)` for `---`. A
/// library file's parse may leave a constant's value to be parsed the first time it is read
/// (`parser::parse_file_for_target`); it then reads the same as a full parse's.
#[derive(Clone)]
pub struct DeclValue(Value);

#[derive(Clone)]
enum Value {
    Parsed(Option<Expr>),
    Deferred(crate::parser::DeferredValue),
}

impl From<Option<Expr>> for DeclValue {
    fn from(value: Option<Expr>) -> Self {
        Self(Value::Parsed(value))
    }
}

impl From<Expr> for DeclValue {
    fn from(value: Expr) -> Self {
        Self(Value::Parsed(Some(value)))
    }
}

impl Default for DeclValue {
    fn default() -> Self {
        Self(Value::Parsed(None))
    }
}

/// Shows the value as `get` reads it, parsing a deferred one, so a tree prints the same
/// however its values were parsed.
impl std::fmt::Debug for DeclValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Value::Parsed(value) => value.fmt(f),
            Value::Deferred(deferred) => {
                let parsed = deferred.parsed();

                match &parsed.error {
                    Some(error) => f.debug_tuple("Err").field(error).finish(),
                    None => parsed.value.fmt(f),
                }
            }
        }
    }
}

/// Two values are equal when they read the same, parsing a deferred one: the same expression,
/// or the same syntax error. Compared by [`crate::parser::same_ranges`], two deferred values are
/// equal when they are in the same place and state, and nothing is parsed.
impl structeq::StructEq<crate::parser::Compare> for DeclValue {
    fn struct_eq(&self, other: &Self, cx: &crate::parser::Compare) -> bool {
        if let (Value::Deferred(a), Value::Deferred(b)) = (&self.0, &other.0)
            && a.reads_as(b)
        {
            return true;
        }

        if !cx.read_deferred {
            match (&self.0, &other.0) {
                (Value::Deferred(a), Value::Deferred(b)) => return a.parts() == b.parts(),
                (Value::Deferred(_), _) | (_, Value::Deferred(_)) => return false,
                _ => {}
            }
        }

        match (self.findings().error, other.findings().error) {
            (None, None) => self.get().struct_eq(&other.get(), cx),
            (Some(a), Some(b)) => a.struct_eq(b, cx),
            _ => false,
        }
    }
}

impl DeclValue {
    pub(crate) fn deferred(value: crate::parser::DeferredValue) -> Self {
        Self(Value::Deferred(value))
    }

    /// The value, parsed now if the parser deferred it. A deferred value that fails to parse
    /// reads as `None`, and [`DeclValue::findings`] holds the error.
    ///
    /// ```
    /// use jaic_syntax::ast::StmtKind;
    /// use jaic_syntax::parser::{PlatformTarget, parse_file_for_target};
    /// use jaic_syntax::source::FileId;
    ///
    /// let target = PlatformTarget {
    ///     os: "LINUX",
    ///     cpu: "X64",
    ///     architecture: "X64",
    /// };
    /// let file = parse_file_for_target(FileId(0), &"N :: 1 + 2;".into(), target).unwrap();
    /// let StmtKind::Decl(decl) = &file.stmts[0].kind else {
    ///     unreachable!()
    /// };
    ///
    /// assert!(decl.value.is_pending());
    /// assert!(decl.value.get().is_some());
    /// assert!(!decl.value.is_pending());
    /// ```
    #[must_use]
    pub fn get(&self) -> Option<&Expr> {
        match &self.0 {
            Value::Parsed(value) => value.as_ref(),
            Value::Deferred(deferred) => deferred.parsed().value.as_ref(),
        }
    }

    /// The value for editing, parsed now if the parser deferred it.
    pub fn get_mut(&mut self) -> Option<&mut Expr> {
        self.slot().as_mut()
    }

    /// The value as an `Option` to edit or replace, parsed now if the parser deferred it. What
    /// the parse found ([`DeclValue::findings`]) is dropped.
    pub fn slot(&mut self) -> &mut Option<Expr> {
        if let Value::Deferred(deferred) = &mut self.0 {
            let value = deferred.parsed_mut().value.take();

            self.0 = Value::Parsed(value);
        }

        match &mut self.0 {
            Value::Parsed(value) => value,
            Value::Deferred(_) => unreachable!("made parsed above"),
        }
    }

    /// Replaces the value.
    pub fn set(&mut self, value: Option<Expr>) {
        self.0 = Value::Parsed(value);
    }

    /// Takes the value out, parsing a deferred one, and leaves `None`.
    pub fn take(&mut self) -> Option<Expr> {
        self.slot().take()
    }

    /// Whether there is a value (`x: T;` has none). Never parses a deferred value.
    #[must_use]
    pub fn is_some(&self) -> bool {
        match &self.0 {
            Value::Parsed(value) => value.is_some(),
            Value::Deferred(_) => true,
        }
    }

    /// Whether there is no value. Never parses a deferred value.
    #[must_use]
    pub fn is_none(&self) -> bool {
        !self.is_some()
    }

    /// The value if it has been parsed, without parsing a deferred one: `None` both for no
    /// value and for one still waiting. A deferred value is never one that loading its file
    /// reads (an exported procedure, a library, an import).
    #[must_use]
    pub fn get_parsed(&self) -> Option<&Expr> {
        match &self.0 {
            Value::Parsed(value) => value.as_ref(),
            Value::Deferred(deferred) if deferred.is_parsed() => deferred.parsed().value.as_ref(),
            Value::Deferred(_) => None,
        }
    }

    /// Where a value still waiting is, and the parser state it will be read in, for
    /// [`crate::parser::stub_shape`].
    pub(crate) fn pending_parts(&self) -> Option<(u32, u32, bool, [u16; 3])> {
        match &self.0 {
            Value::Deferred(deferred) if !deferred.is_parsed() => Some(deferred.parts()),
            _ => None,
        }
    }

    /// A value read when it is first asked for, from the stub of a declaration.
    pub(crate) fn stubbed(value: crate::parser::DeferredValue) -> Self {
        Self(Value::Deferred(value))
    }

    /// Whether the value is still waiting to be parsed.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        matches!(&self.0, Value::Deferred(deferred) if !deferred.is_parsed())
    }

    /// The value's span; never parses a deferred value (whose span runs from its first token to
    /// its last).
    #[must_use]
    pub fn span(&self) -> Option<Span> {
        match &self.0 {
            Value::Parsed(value) => value.as_ref().map(|v| v.span),
            Value::Deferred(deferred) => Some(deferred.span()),
        }
    }

    /// What parsing a deferred value found: a syntax error, and the constructs read leniently.
    /// Parses it now if it has not been; empty for a value parsed with its file.
    #[must_use]
    pub fn findings(&self) -> BodyFindings<'_> {
        match &self.0 {
            Value::Deferred(deferred) => {
                let parsed = deferred.parsed();

                BodyFindings {
                    error: parsed.error.as_deref(),
                    lenient: &parsed.lenient,
                }
            }
            Value::Parsed(_) => BodyFindings::default(),
        }
    }

    /// The deferred value still waiting to be parsed, if that is what this is.
    pub(crate) fn pending(&self) -> Option<&crate::parser::DeferredValue> {
        match &self.0 {
            Value::Deferred(deferred) if !deferred.is_parsed() => Some(deferred),
            _ => None,
        }
    }
}
