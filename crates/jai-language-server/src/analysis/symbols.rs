//! The document symbol tree: declarations, their children and the scopes of local bindings,
//! built from the parsed file.
use jaic::ast::{Block, Decl, EnumItem, ExprKind, Stmt, StmtKind, StructLit};
use jaic::parser::ide_facts::{self, DeclClass, TopLevelKind, Visibility};

use super::{Analysis, Context, Placement, Span, SymbolRow, span_of};
use crate::{DiagnosticCode, DiagnosticSeverity, DocumentUri, SymbolKind, position::LineIndex};

impl Analysis {
    pub(super) fn top_level(
        &mut self,
        tree: &jaic::parser::Tree,
        uri: &DocumentUri,
        index: &LineIndex,
        context: &Context,
    ) {
        let whole = Span::new(0, context.text.len());

        for item in tree.top_level() {
            // The item's own spans are in its frame; where it is in the text is not.
            let context = &context.in_frame(item.frame);
            let span = span_of(item.span);
            let private = item.visibility == Visibility::File;

            match item.kind {
                TopLevelKind::Decl(decl) => {
                    self.declaration(
                        decl,
                        span,
                        Placement {
                            scope: whole,
                            parent: None,
                            local: false,
                            private,
                            visibility: Some(item.visibility),
                        },
                        context,
                    );
                }
                TopLevelKind::Import(import) => {
                    if let Some(name) = import.name {
                        self.add(
                            SymbolRow {
                                name: name.name,
                                kind: SymbolKind::Namespace,
                                location: span,
                                selection: context.span(name.span),
                                scope: whole,
                                parent: None,
                                local: false,
                                parameter: false,
                                file_private: private,
                                visibility: None,
                                readonly: true,
                            },
                            context,
                        );
                    }
                }
                TopLevelKind::Load(path, at) => match uri.load(path) {
                    Ok(target) => self.loads.push((target, span_of(at))),
                    Err(_) => self.diagnostic(
                        index,
                        context.text,
                        span_of(at),
                        DiagnosticSeverity::Warning,
                        DiagnosticCode::Source,
                        "This #load target is unavailable in the closed document VFS.",
                    ),
                },
                TopLevelKind::Assert(_) | TopLevelKind::ModuleParameters(_) => {}
            }
        }
    }

    /// The declaration's value decides the symbol kind, and whether it is read-only.
    pub(super) fn kind_of(decl: &Decl) -> (SymbolKind, bool) {
        match ide_facts::decl_class(decl) {
            DeclClass::Variable => (SymbolKind::Variable, false),
            DeclClass::Procedure => (SymbolKind::Function, false),
            DeclClass::Struct => (SymbolKind::Struct, false),
            DeclClass::Enum => (SymbolKind::Enum, false),
            DeclClass::TypeAlias => (SymbolKind::TypeAlias, false),
            DeclClass::Library => (SymbolKind::Namespace, true),
            DeclClass::Constant => (SymbolKind::Constant, true),
        }
    }

    pub(super) fn declaration(
        &mut self,
        decl: &Decl,
        span: Span,
        place: Placement,
        context: &Context,
    ) {
        let Placement {
            scope,
            parent,
            local,
            private,
            visibility,
        } = place;
        let (kind, readonly) = Self::kind_of(decl);

        for name in &decl.names {
            let Some(id) = self.add(
                SymbolRow {
                    name: name.name,
                    kind,
                    location: span,
                    selection: context.span(name.span),
                    scope,
                    parent,
                    local,
                    parameter: false,
                    file_private: private,
                    visibility,
                    readonly,
                },
                context,
            ) else {
                continue;
            };
            let Some(value) = decl.value.get() else {
                continue;
            };

            match &value.kind {
                ExprKind::Proc(lit) => {
                    let inner = context.span(lit.header.span.to(value.span));

                    for param in &lit.header.params {
                        if let Some(param_name) = param.name {
                            self.add(
                                SymbolRow {
                                    name: param_name.name,
                                    kind: SymbolKind::Variable,
                                    location: context.span(param.span),
                                    selection: context.span(param_name.span),
                                    scope: inner,
                                    parent: Some(id),
                                    local: true,
                                    parameter: true,
                                    file_private: true,
                                    visibility: None,
                                    readonly: false,
                                },
                                context,
                            );
                        }
                    }

                    if let Some(body) = lit.body() {
                        self.block(body, Some(id), context);
                    }
                }
                ExprKind::Struct(record) => self.record(record, id, context),
                ExprKind::Enum(lit) => {
                    let mut pending: Vec<&EnumItem> = lit.items.iter().rev().collect();

                    while let Some(item) = pending.pop() {
                        match item {
                            EnumItem::Member(member) => {
                                self.add(
                                    SymbolRow {
                                        name: member.name.name,
                                        kind: SymbolKind::EnumMember,
                                        location: context.span(member.name.span),
                                        selection: context.span(member.name.span),
                                        scope: context.span(lit.span),
                                        parent: Some(id),
                                        local: false,
                                        parameter: false,
                                        file_private: true,
                                        visibility: None,
                                        readonly: true,
                                    },
                                    context,
                                );
                            }
                            EnumItem::If {
                                then_items,
                                else_items,
                                ..
                            } => {
                                pending.extend(else_items.iter().rev());
                                pending.extend(then_items.iter().rev());
                            }
                            EnumItem::Insert(_) | EnumItem::Using(..) => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub(super) fn record(&mut self, record: &StructLit, parent: usize, context: &Context) {
        let scope = context.span(record.span);
        let mut pending: Vec<&Stmt> = record.body.iter().rev().collect();

        while let Some(stmt) = pending.pop() {
            match &stmt.kind {
                StmtKind::Decl(decl) => {
                    if (decl.using || decl.as_)
                        && self.rows[parent].kind == SymbolKind::Struct
                        && let Some(base) = decl.ty.as_ref().and_then(base_type)
                    {
                        self.bases.push((parent, base));
                    }

                    let (kind, readonly) = Self::kind_of(decl);
                    let kind = if kind == SymbolKind::Variable {
                        SymbolKind::Property
                    } else {
                        kind
                    };

                    for name in &decl.names {
                        let Some(id) = self.add(
                            SymbolRow {
                                name: name.name,
                                kind,
                                location: context.span(stmt.span),
                                selection: context.span(name.span),
                                scope,
                                parent: Some(parent),
                                local: false,
                                parameter: false,
                                file_private: true,
                                visibility: None,
                                readonly,
                            },
                            context,
                        ) else {
                            continue;
                        };

                        if let Some(ExprKind::Struct(nested)) = decl.value.get().map(|v| &v.kind) {
                            self.record(nested, id, context);
                        }
                    }
                }
                StmtKind::StaticIf(boxed) => {
                    let jaic::ast::StaticIfStmt {
                        then_branch,
                        else_branch,
                        ..
                    } = &**boxed;

                    pending.extend(else_branch.iter().rev());
                    pending.extend(then_branch.iter().rev());
                }
                _ => {}
            }
        }
    }

    pub(super) fn block(&mut self, block: &Block, parent: Option<usize>, context: &Context) {
        self.statements(&block.stmts, context.span(block.span), parent, context);
    }

    pub(super) fn statements(
        &mut self,
        body: &[Stmt],
        scope: Span,
        parent: Option<usize>,
        context: &Context,
    ) {
        for stmt in body {
            self.statement(stmt, scope, parent, context);
        }
    }

    pub(super) fn nested(&mut self, stmt: &Stmt, parent: Option<usize>, context: &Context) {
        let scope = context.span(stmt.span);

        match &stmt.kind {
            StmtKind::Block(block) => self.statements(&block.stmts, scope, parent, context),
            _ => self.statement(stmt, scope, parent, context),
        }
    }

    pub(super) fn statement(
        &mut self,
        stmt: &Stmt,
        scope: Span,
        parent: Option<usize>,
        context: &Context,
    ) {
        match &stmt.kind {
            StmtKind::Decl(decl) => {
                self.declaration(
                    decl,
                    context.span(stmt.span),
                    Placement {
                        scope,
                        parent,
                        local: true,
                        private: true,
                        visibility: None,
                    },
                    context,
                );
            }
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                self.nested(then_branch, parent, context);

                if let Some(branch) = else_branch {
                    self.nested(branch, parent, context);
                }
            }
            StmtKind::Block(block) => {
                self.statements(&block.stmts, context.span(stmt.span), parent, context);
            }
            StmtKind::While(w) => self.nested(&w.body, parent, context),
            StmtKind::Defer {
                body, ..
            } => self.nested(body, parent, context),
            StmtKind::PushContext(p) => self.nested(&p.body, parent, context),
            StmtKind::For(for_loop) => {
                let span = context.span(stmt.span);

                for name in [for_loop.it, for_loop.index].into_iter().flatten() {
                    self.add(
                        SymbolRow {
                            name: name.name,
                            kind: SymbolKind::Variable,
                            location: span,
                            selection: context.span(name.span),
                            scope: span,
                            parent,
                            local: true,
                            parameter: false,
                            file_private: true,
                            visibility: None,
                            readonly: false,
                        },
                        context,
                    );
                }

                self.nested(&for_loop.body, parent, context);
            }
            StmtKind::Switch(boxed) => {
                let jaic::ast::SwitchStmt {
                    cases, ..
                } = &**boxed;

                for case in cases {
                    self.statements(&case.body, context.span(case.span), parent, context);
                }
            }
            StmtKind::Expr(_)
            | StmtKind::Assign {
                ..
            }
            | StmtKind::Return {
                ..
            }
            | StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::Remove(_)
            | StmtKind::Empty => {}
            // Unknown scope producers must not let a global masquerade as a local binding.
            _ => self.opaque_scopes.push(context.span(stmt.span)),
        }
    }
}

/// The name of the type a member is declared with: `Base`, or `Base` of `Base(float)`.
fn base_type(ty: &jaic::ast::Expr) -> Option<jaic::intern::Sym> {
    match &ty.kind {
        ExprKind::Ident(name, _) => Some(*name),
        ExprKind::Member(_, name, _) => Some(name.name),
        ExprKind::Call {
            callee, ..
        } => base_type(callee),
        _ => None,
    }
}
