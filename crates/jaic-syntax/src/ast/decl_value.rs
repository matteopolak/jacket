//! The value of a [`Decl`](super::Decl), which the parser may leave to be parsed on first use.
use super::{BodyFindings, EnumItem, Expr, ExprKind, Ident, Span};

/// The value of a declaration: `None` to default-initialize, `Some(Uninit)` for `---`. A
/// library file's parse may leave a value to be parsed the first time it is read
/// (`parser::parse_file_for_target`); it then reads the same as a full parse's.
#[derive(Clone)]
pub struct DeclValue(Value);

#[derive(Clone)]
enum Value {
    Parsed(Option<Expr>),
    Deferred(crate::parser::DeferredValue),
    /// The enum of a `using` declaration's stub. Boxed: `Decl` holds this, and few values are one.
    NamedEnum(Box<NamedEnum>),
}

/// An enum still to be parsed, whose members' names are known.
#[derive(Clone)]
struct NamedEnum {
    value: crate::parser::DeferredValue,
    /// The spans name the file the value was made for (`DeclValue::enum_member_names`).
    members: Vec<Ident>,
}

/// A value by whether the file's parse read it.
enum Read<'a> {
    Parsed(&'a Option<Expr>),
    Deferred(&'a crate::parser::DeferredValue),
}

impl Value {
    fn read(&self) -> Read<'_> {
        match self {
            Value::Parsed(value) => Read::Parsed(value),
            Value::Deferred(deferred) => Read::Deferred(deferred),
            Value::NamedEnum(named) => Read::Deferred(&named.value),
        }
    }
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
        match self.0.read() {
            Read::Parsed(value) => value.fmt(f),
            Read::Deferred(deferred) => {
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
            match (self.0.read(), other.0.read()) {
                (Read::Deferred(a), Read::Deferred(b)) => return a.parts() == b.parts(),
                // Whether a procedure's header is left for later depends on what is written before
                // the procedure: it is read, and the body still stands for its place.
                (Read::Deferred(one), _) | (_, Read::Deferred(one)) if one.is_procedure() => {}
                (Read::Deferred(_), _) | (_, Read::Deferred(_)) => return false,
                _ => {}
            }
        }

        // What a stub says of an enum's members must be what its text says.
        if !self.names_its_members() || !other.names_its_members() {
            return false;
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
        match self.0.read() {
            Read::Parsed(value) => value.as_ref(),
            Read::Deferred(deferred) => deferred.parsed().value.as_ref(),
        }
    }

    /// The value for editing, parsed now if the parser deferred it.
    pub fn get_mut(&mut self) -> Option<&mut Expr> {
        self.slot().as_mut()
    }

    /// The value as an `Option` to edit or replace, parsed now if the parser deferred it. What
    /// the parse found ([`DeclValue::findings`]) is dropped.
    pub fn slot(&mut self) -> &mut Option<Expr> {
        let deferred = match &mut self.0 {
            Value::Parsed(_) => None,
            Value::Deferred(deferred) => Some(deferred),
            Value::NamedEnum(named) => Some(&mut named.value),
        };

        if let Some(deferred) = deferred {
            let value = deferred.parsed_mut().value.take();

            self.0 = Value::Parsed(value);
        }

        match &mut self.0 {
            Value::Parsed(value) => value,
            Value::Deferred(_) | Value::NamedEnum(_) => unreachable!("made parsed above"),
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
        match self.0.read() {
            Read::Parsed(value) => value.is_some(),
            Read::Deferred(_) => true,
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
        match self.0.read() {
            Read::Parsed(value) => value.as_ref(),
            Read::Deferred(deferred) if deferred.is_parsed() => deferred.parsed().value.as_ref(),
            Read::Deferred(_) => None,
        }
    }

    /// The name of each member when the value is an enum that has nothing else in it (no
    /// `#insert`, `using` or `#if`). Never parses a deferred value: `None` for one still
    /// waiting, unless it was made with the names ([`crate::parser::StubKind::UsingEnum`]).
    #[must_use]
    pub fn enum_member_names(&self) -> Option<Vec<Ident>> {
        if let Value::NamedEnum(named) = &self.0 {
            // The file may have moved since the value was made.
            let file = named.value.file();
            let members = named.members.iter().map(|member| Ident {
                name: member.name,
                span: Span {
                    file,
                    ..member.span
                },
            });

            return Some(members.collect());
        }

        written_members(self.get_parsed()?)
    }

    /// Whether the member names the value was made with, if it was, are those its text has.
    fn names_its_members(&self) -> bool {
        !matches!(&self.0, Value::NamedEnum(_))
            || self.get().and_then(written_members) == self.enum_member_names()
    }

    /// Where a value still waiting is, and the parser state it will be read in, for
    /// [`crate::parser::stub_shape`].
    pub(crate) fn pending_parts(&self) -> Option<(u32, u32, bool, [u16; 3])> {
        match self.0.read() {
            Read::Deferred(deferred) if !deferred.is_parsed() => Some(deferred.parts()),
            _ => None,
        }
    }

    /// A value read when it is first asked for, from the stub of a declaration.
    pub(crate) fn stubbed(value: crate::parser::DeferredValue) -> Self {
        Self(Value::Deferred(value))
    }

    /// [`DeclValue::stubbed`] for an enum whose members are named `members`.
    pub(crate) fn stubbed_enum(value: crate::parser::DeferredValue, members: Vec<Ident>) -> Self {
        Self(Value::NamedEnum(Box::new(NamedEnum {
            value,
            members,
        })))
    }

    /// Whether the value is still waiting to be parsed.
    #[must_use]
    pub fn is_pending(&self) -> bool {
        matches!(self.0.read(), Read::Deferred(deferred) if !deferred.is_parsed())
    }

    /// The value's span; never parses a deferred value (whose span runs from its first token to
    /// its last).
    #[must_use]
    pub fn span(&self) -> Option<Span> {
        match self.0.read() {
            Read::Parsed(value) => value.as_ref().map(|v| v.span),
            Read::Deferred(deferred) => Some(deferred.span()),
        }
    }

    /// What parsing a deferred value found: a syntax error, and the constructs read leniently.
    /// Parses it now if it has not been; empty for a value parsed with its file.
    #[must_use]
    pub fn findings(&self) -> BodyFindings<'_> {
        match self.0.read() {
            Read::Deferred(deferred) => {
                let parsed = deferred.parsed();

                BodyFindings {
                    error: parsed.error.as_deref(),
                    lenient: &parsed.lenient,
                }
            }
            Read::Parsed(_) => BodyFindings::default(),
        }
    }

    /// Whether the value is a procedure or a lambda. Does not parse a value whose text says so.
    #[must_use]
    pub fn is_procedure(&self) -> bool {
        if let Read::Deferred(deferred) = self.0.read()
            && deferred.is_procedure()
        {
            return true;
        }

        matches!(
            self.get().map(|v| &v.kind),
            Some(crate::ast::ExprKind::Proc(_) | crate::ast::ExprKind::Lambda { .. })
        )
    }

    /// The deferred value still waiting to be parsed, if that is what this is.
    pub(crate) fn pending(&self) -> Option<&crate::parser::DeferredValue> {
        match self.0.read() {
            Read::Deferred(deferred) if !deferred.is_parsed() => Some(deferred),
            _ => None,
        }
    }
}

/// The names of the members of the enum `value`, when it is one with only members in it.
fn written_members(value: &Expr) -> Option<Vec<Ident>> {
    let ExprKind::Enum(lit) = &value.kind else {
        return None;
    };

    lit.items
        .iter()
        .map(|item| match item {
            EnumItem::Member(member) => Some(member.name),
            _ => None,
        })
        .collect()
}
