//! The file a rule looks at: its syntax tree, tokens and text, the procedures in it, and
//! helpers to walk statements and expressions and to read source text.
use jaic::ast::{Expr, ExprKind as E, File, Stmt, StmtKind as S};
use jaic::intern::Sym;
use jaic::lexer::Comment;
use jaic::sema::Compiler;
use jaic::source::Span;

pub(crate) struct Cx<'a> {
    /// The file's text, tokens, comments and procedures.
    pub site: Site<'a>,
    pub lifetime_mode: jacket_config::LifetimeMode,
    /// Links in doc comments that name nothing (`broken_doc_link`).
    pub doc_links: Vec<crate::rules::broken_doc_link::Broken>,
    /// The names of the rules the pass runs over the file.
    pub rules: Vec<&'static str>,
    /// The configured nesting limit (`excessive_nesting`).
    pub max_nesting: usize,
    /// The configured complexity limit (`cognitive_complexity`).
    pub max_complexity: usize,
    /// The configured parameter limit (`too_many_arguments`).
    pub max_arguments: usize,
    /// The configured `bool` parameter limit (`excessive_bools`).
    pub max_bools: usize,
    /// The configured size limit for local arrays in bytes (`large_stack_array`).
    pub max_stack_array_bytes: usize,
    /// The configured limit for a procedure's fixed-size locals in bytes (`freestanding`).
    pub max_frame_bytes: usize,
    /// Which numbers `magic_number` lets through.
    pub magic_numbers: crate::config::MagicNumbers,
    /// What rules remember across the files of this run.
    pub run: &'a crate::rules::RunState,
    /// The top-level statements whose findings the pass reuses (`crate::reuse`), sorted.
    pub(crate) reused: Vec<(usize, usize)>,
    /// The rule running has procedure scope: it checks only the code outside `reused`.
    pub(crate) skip_reused: std::cell::Cell<bool>,
}

impl<'a> std::ops::Deref for Cx<'a> {
    type Target = Site<'a>;

    fn deref(&self) -> &Site<'a> {
        &self.site
    }
}

impl<'a> Cx<'a> {
    pub(crate) fn new(
        compiler: &'a Compiler,
        text: &'a str,
        ast: &'a File,
        tokens: &'a jaic::lexer::TokenList,
        comments: &'a [Comment],
        imports: Vec<jaic::meaning::rules::unused_import::Unused>,
        run: &'a crate::rules::RunState,
    ) -> Self {
        Self {
            site: {
                let mut site = Site::new(compiler, text, ast, tokens, comments);

                site.imports = imports;
                site
            },
            doc_links: Vec::new(),
            lifetime_mode: jacket_config::LifetimeMode::Must,
            rules: Vec::new(),
            max_nesting: crate::config::DEFAULT_MAX_NESTING,
            max_complexity: crate::config::DEFAULT_MAX_COMPLEXITY,
            max_arguments: crate::config::DEFAULT_MAX_ARGUMENTS,
            max_bools: crate::config::DEFAULT_MAX_BOOLS,
            max_stack_array_bytes: crate::config::DEFAULT_MAX_STACK_ARRAY_BYTES,
            max_frame_bytes: crate::config::DEFAULT_MAX_FRAME_BYTES,
            magic_numbers: crate::config::MagicNumbers::default(),
            run,
            reused: Vec::new(),
            skip_reused: std::cell::Cell::new(false),
        }
    }

    /// Whether the rule running checks the code at byte offset `at`: all of it, unless the
    /// pass reuses the findings of a procedure-scope rule there (`crate::reuse`).
    pub(crate) fn checks(&self, at: usize) -> bool {
        !self.skip_reused.get() || self.unreused(at)
    }

    /// Whether the code at `at` is checked again by rules of procedure scope.
    pub(crate) fn unreused(&self, at: usize) -> bool {
        !crate::reuse::in_ranges(&self.reused, at)
    }

    /// The procedures the rule running checks (see [`Cx::checks`]).
    pub(crate) fn checked_procs(&self) -> impl Iterator<Item = &ProcSite<'a>> {
        self.procs
            .iter()
            .filter(|p| self.checks(p.header.span.start as usize))
    }
}

pub(crate) use jaic::meaning::{ProcSite, Site};

/// Strip parentheses the parser kept in a span: the text of an expression as written.
pub(crate) fn is_atom(e: &Expr) -> bool {
    matches!(
        e.kind,
        E::Ident(_, _)
            | E::Member(..)
            | E::Call { .. }
            | E::Index(..)
            | E::Int(..)
            | E::Float(..)
            | E::Str(_)
            | E::Bool(_)
            | E::Null
    )
}

/// The identifier an access path starts from: `a` of `a.b[i].c`.
pub(crate) fn root_ident(e: &Expr) -> Option<(Sym, Span)> {
    match &e.kind {
        E::Ident(n, _) => Some((*n, e.span)),
        E::Member(base, ..) | E::Index(base, _) => root_ident(base),
        E::Unary(jaic::ast::UnOp::Deref, base) => root_ident(base),
        _ => None,
    }
}

/// `a`, `a.b`, `a.b.c`: names and member accesses only.
pub(crate) fn is_path(e: &Expr) -> bool {
    match &e.kind {
        E::Ident(..) => true,
        E::Member(base, ..) => is_path(base),
        _ => false,
    }
}

pub use jaic::meaning::Recorded;

/// The single statement within nested braces, or the unbraced statement.
pub(crate) fn only_statement(body: &Stmt) -> Option<&Stmt> {
    match &body.kind {
        S::Block(b) => match b.stmts.as_slice() {
            [one] => only_statement(one),
            _ => None,
        },
        _ => Some(body),
    }
}
