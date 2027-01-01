//! Enums whose members are constants of the scope around them: `using E :: enum { A; }` and an
//! `enum { A; }` that has no name.
use super::{Arc, Compiler, Result, ScopeId, Span, Sym, ast, err_help};
use crate::diagnostics::Code;

/// The start of the names the compiler makes for enums that have none.
const UNNAMED: &str = "\0enum";

/// Whether `name` was made for an enum that has no name.
pub(super) fn is_unnamed(name: Sym) -> bool {
    name.as_str().starts_with(UNNAMED)
}

/// The name made for the enum `value`, which has none: where it is written tells it apart.
pub(super) fn unnamed_enum_name(value: &ast::Expr) -> Sym {
    Sym::intern(&format!("{UNNAMED}{}", value.span.start))
}

/// The constant that holds the type of `value`, an enum written as a statement.
fn unnamed_enum(value: &ast::Expr) -> Arc<ast::Decl> {
    let name = ast::Ident {
        name: unnamed_enum_name(value),
        span: value.span,
    };

    constant(name, value.clone())
}

fn constant(name: ast::Ident, value: ast::Expr) -> Arc<ast::Decl> {
    Arc::new(ast::Decl {
        id: ast::AstId::fresh(),
        names: crate::few::Few::one(name),
        kind: ast::DeclKind::Const,
        ty: None,
        span: value.span,
        value: value.into(),
        using: false,
        as_: false,
        backtick: false,
        notes: ast::Notes::default(),
        rare: None,
    })
}

/// `A :: E.A;` for each member of the enum `decl` declares, or `None` when some of its members
/// are not written out.
fn member_constants(decl: &ast::Decl) -> Option<Vec<Arc<ast::Decl>>> {
    let [owner] = decl.names.as_slice() else {
        return None;
    };
    let owner = owner.name;
    let at = |kind, span: Span| ast::Expr {
        kind,
        span,
        parens: None,
        id: crate::ast::AstId::fresh(),
    };

    Some(
        decl.value
            .enum_member_names()?
            .into_iter()
            .map(|member| {
                let enum_type = at(
                    ast::ExprKind::Ident(owner, crate::ast::AstId::fresh()),
                    member.span,
                );
                let value =
                    ast::ExprKind::Member(Box::new(enum_type), member, crate::ast::AstId::fresh());

                constant(member, at(value, member.span))
            })
            .collect(),
    )
}

/// The constants `decl` adds to its scope besides its own names: the members of the enum in
/// `using E :: enum { A; }`. `None` when `decl` is not such a declaration, or some members are
/// not written out.
pub(super) fn using_enum_constants(decl: &ast::Decl) -> Option<Vec<Arc<ast::Decl>>> {
    (decl.using && decl.kind == ast::DeclKind::Const)
        .then(|| member_constants(decl))
        .flatten()
}

/// The constants the statement `stmt` of a procedure or struct body declares.
pub(super) fn body_constants(stmt: &ast::Stmt) -> Result<Vec<Arc<ast::Decl>>> {
    match &stmt.kind {
        ast::StmtKind::Decl(decl) if decl.kind == ast::DeclKind::Const => {
            let mut constants = vec![decl.clone()];

            constants.extend(using_enum_constants(decl).unwrap_or_default());

            Ok(constants)
        }
        ast::StmtKind::Expr(value) if matches!(value.kind, ast::ExprKind::Enum(_)) => {
            let decl = unnamed_enum(value);
            let Some(members) = member_constants(&decl) else {
                return err_help(
                    Code::EnumBodyInvalid,
                    value.span,
                    "an enum with no name has to list its members",
                    "give it a name, as in `using Color :: enum { ... }`",
                );
            };
            let mut constants = vec![decl];

            constants.extend(members);

            Ok(constants)
        }
        _ => Ok(Vec::new()),
    }
}

impl Compiler {
    /// Resolves the type of an enum with no name, a statement of a body with the scope `scope`.
    pub(super) fn check_unnamed_enum(&mut self, scope: ScopeId, value: &ast::Expr) -> Result<()> {
        for id in self.lookup(scope, unnamed_enum_name(value))? {
            self.resolve_entity(id)?;
        }

        Ok(())
    }
}
