//! The identifier after a `.`, and the declaration of a struct field.
use super::Exporter;
use super::constants::node;
use super::flags::ident_flags;
use crate::records::RecordTag;
use crate::sema::{Sym, TypeId, ast};

impl Exporter<'_> {
    /// The `Code_Ident` of the member `name` of the access `node`, with its declaration and type
    /// as checking found them.
    pub(super) fn member_ident(&mut self, node: ast::AstId, name: ast::Ident) -> i64 {
        let mut rec = self.node(RecordTag::CodeIdent, node::IDENT, name.span);

        rec.str("name", name.name.as_str().as_bytes())
            .int("flags", ident_flags::IS_RHS_OF_DOT_DEREFERENCE);

        // Only a reader of `resolved_declaration` pays for the declaration.
        let decl = self
            .typed_target(node)
            .filter(|_| self.reads("Code_Ident", "resolved_declaration"))
            .and_then(|target| self.target_declaration(name.name, target));

        let ty = self.typed_type(node).flatten();

        self.resolve_to(&mut rec, decl, ty);
        self.add(rec)
    }

    /// The field `name` written in the body of the struct `owner`, as its declaration reads.
    pub(super) fn field_declaration(&mut self, owner: TypeId, name: Sym) -> Option<i64> {
        let c = self.c.as_deref_mut()?;
        let owner = c.ty.types.as_struct(c.ty.types.repr_struct(owner))?;
        let source = c.ty.struct_asts.get(&owner)?;
        let (scope, lit) = (source.scope, source.lit.clone());

        if let Some(&decl) = c.meta.export.field_decls.get(&(scope, name)) {
            return (decl != 0).then_some(decl);
        }

        let (stmt, at) = lit.body.iter().find_map(|stmt| match &stmt.kind {
            ast::StmtKind::Decl(d) => d
                .names
                .iter()
                .position(|n| n.name == name)
                .map(|at| (stmt, at)),
            _ => None,
        })?;

        // A field whose type names itself finds nothing while it is being exported.
        c.meta.export.field_decls.insert((scope, name), 0);

        // The declaration is not part of the tree being exported: read in the struct's own
        // scope, with its nodes and locals kept apart.
        let outer_scope = std::mem::replace(&mut self.scope, scope);
        let outer_sub = std::mem::take(&mut self.sub);
        let outer_locals = std::mem::take(&mut self.locals);
        let outer_blocks = self.open_blocks.len();
        let record = self.stmt(stmt);
        let decl = match &stmt.kind {
            ast::StmtKind::Decl(d) if d.names.len() > 1 => self.compound_members.get(at).copied(),
            _ => record,
        };

        self.open_blocks.truncate(outer_blocks);
        self.locals = outer_locals;
        self.sub = outer_sub;
        self.scope = outer_scope;
        self.c
            .as_deref_mut()?
            .meta
            .export
            .field_decls
            .insert((scope, name), decl.unwrap_or(0));
        decl
    }
}
