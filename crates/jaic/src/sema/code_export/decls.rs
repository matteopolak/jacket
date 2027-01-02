//! Exporting declarations, enums and struct literals.
use jaic_syntax::ast::walk::{Node, body_extent};

use super::Exporter;
use super::constants::node;
use super::flags::{decl_flags, if_flags, node_flags, struct_flags};
use crate::builtin_keys::SyntaxKey;
use crate::lexicon::directive;
use crate::records::{Field, FieldRef, Item, Record, RecordTag};
use crate::sema::scope::Resolved;
use crate::sema::typed::{Place, Unit};
use crate::sema::{Span, Sym, TypeId, Value, ast};
use crate::types::{LayoutState, TypeKind};

impl Exporter<'_> {
    /// A declaration inside a body or struct, with its type once the body was lowered.
    pub(super) fn local_decl(&mut self, d: &ast::Decl) -> i64 {
        if d.names.len() > 1 {
            return self.compound_decl(d);
        }

        let name = d.names.first().map_or(Sym::intern(""), |n| n.name);
        let declared = self.declared(d.id, 0);
        // A constant nothing has used yet is checked now, to know its type.
        let ty = declared.map(|declared| declared.ty).or_else(|| {
            (d.kind == ast::DeclKind::Const)
                .then(|| self.constant(name))?
                .map(|(_, ty)| ty)
                .filter(|&ty| ty != TypeId::COMPILE_TIME)
        });
        let rec = self.decl(d, name, ty, None, true, 0);

        // `x := value`: the value has the declared type (its own typing may not see locals).
        if d.ty.is_none()
            && let Some(FieldRef::Ref(ty)) = self.r.field(rec, "type")
            && let Some(FieldRef::Ref(value)) = self.r.field(rec, "expression")
            && value != 0
            && let Some(value) = self.r.get_mut(value)
            && value
                .field("type")
                .is_none_or(|t| matches!(t, FieldRef::Ref(0)))
        {
            value.set("type", Field::Item(Item::Ref(ty)));
        }

        for n in &d.names {
            self.locals.push((n.name, rec));
        }

        self.note_declaration(declared, rec);

        rec
    }

    /// `a, b := f();` / `a, b: int = 1, 2;` / `a=, b := f();`: the names (declarations, or
    /// identifiers for `=` targets) in `comma_separated_assignment`, the shared type and
    /// values in a nameless `declaration_properties`.
    fn compound_decl(&mut self, d: &ast::Decl) -> i64 {
        let values = if d.extra_values().is_empty() {
            None
        } else {
            let mut ids = Vec::new();

            for v in d.value.get().into_iter().chain(d.extra_values()) {
                let node = self.expr(v);
                let mut a = Record::new(RecordTag::CodeCommaSeparatedArgument);

                a.ptr("node", node);
                ids.push(self.r.add(a));
            }

            let mut rec = self.node(
                RecordTag::CodeCommaSeparatedArguments,
                node::COMMA_SEPARATED_ARGUMENTS,
                d.span,
            );

            rec.refs("arguments", ids);
            Some(self.add(rec))
        };
        // Before the names are in scope: the values may mention variables they shadow.
        let properties = self.decl(d, Sym::intern(""), None, values, false, 0);
        let mut arguments = Vec::new();
        let mut declared = Vec::new();

        for (i, n) in d.names.iter().enumerate() {
            let assign = d.existing().get(i).copied().unwrap_or(false);
            let target = if let Some(Some(place)) = d.targets().get(i) {
                self.expr(place)
            } else if assign {
                self.ident(n.name, None, n.span)
            } else {
                let checked = self.declared(d.id, i);
                let ty = self.node_type(checked.map(|declared| declared.ty));
                let mut rec = self.node(RecordTag::CodeDeclaration, node::DECLARATION, n.span);
                let backticked = d.backtick || d.backtick_names().get(i).copied().unwrap_or(false);

                rec.str("name", n.name.as_str().as_bytes())
                    .ptr("type", ty)
                    .int(
                        "flags",
                        (i64::from(d.kind == ast::DeclKind::Const) * decl_flags::IS_CONSTANT)
                            | if backticked {
                                decl_flags::HAS_SCOPE_MODIFIER
                            } else {
                                0
                            },
                    );
                let id = self.add(rec);

                declared.push((n.name, id));
                self.note_declaration(checked, id);
                id
            };
            let mut a = Record::new(RecordTag::CodeCommaSeparatedArgument);

            a.ptr("node", target).int(
                "modifier",
                if assign {
                    2
                } else {
                    1
                },
            );
            arguments.push(self.r.add(a));
        }

        self.compound_members = declared.iter().map(|&(_, id)| id).collect();
        self.locals.extend(declared);
        let mut names = self.node(
            RecordTag::CodeCommaSeparatedArguments,
            node::COMMA_SEPARATED_ARGUMENTS,
            d.span,
        );

        names.refs("arguments", arguments);
        let names = self.add(names);
        let mut rec = self.node(
            RecordTag::CodeCompoundDeclaration,
            node::COMPOUND_DECLARATION,
            d.span,
        );

        // The notes are the properties' own, which the compound declaration shares.
        let notes: Vec<i64> = match self.r.field(properties, "notes") {
            Some(FieldRef::List(list)) => list
                .iter()
                .filter_map(|item| match item {
                    Item::Ref(id) => Some(id),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };

        rec.ptr("comma_separated_assignment", names)
            .ptr("declaration_properties", properties)
            .refs("notes", notes)
            .int("node_flags", node_flags::ALLOWED_BY_CONTEXT);
        self.add(rec)
    }

    /// The type the constant `name` of the scope being exported stands for.
    pub(super) fn constant_type(&mut self, name: Sym) -> Option<TypeId> {
        match self.constant(name)? {
            (Value::Type(ty), _) => Some(ty),
            _ => None,
        }
    }

    /// The value and type of the constant `name` of the scope being exported, if a lookup
    /// finds one.
    fn constant(&mut self, name: Sym) -> Option<(Value, TypeId)> {
        let scope = self.scope;
        let c = self.c.as_deref_mut()?;
        let id = *c.lookup(scope, name).ok()?.first()?;

        match c.resolve_entity(id).ok()? {
            Resolved::Const {
                value,
                ty,
            } => Some((value, ty)),
            _ => None,
        }
    }

    pub(super) fn decl(
        &mut self,
        d: &ast::Decl,
        name: Sym,
        ty: Option<TypeId>,
        expression: Option<i64>,
        statement: bool,
        extra_flags: i64,
    ) -> i64 {
        let type_inst =
            d.ty.as_ref()
                .filter(|&t| self.follows_or_lists(("Code_Declaration", "type_inst"), [t.into()]))
                .map_or(0, |t| self.type_inst(t));
        let expression = match expression {
            Some(e) => e,
            None => match d.value.get() {
                Some(v)
                    if !self.follows_or_lists(("Code_Declaration", "expression"), [v.into()]) =>
                {
                    0
                }
                Some(v) => match &v.kind {
                    ast::ExprKind::Proc(lit) => {
                        let declared = (d.kind == ast::DeclKind::Const).then_some(name);

                        self.literal_proc(lit, &d.notes, declared, None, v.span)
                    }
                    // `Name :: struct { ... }` inside a body or a struct: the literal is the
                    // type the name stands for.
                    ast::ExprKind::Struct(lit) if d.kind == ast::DeclKind::Const => {
                        let defined = self.constant_type(name);

                        self.struct_lit(lit, defined, name, &d.notes)
                    }
                    ast::ExprKind::Enum(lit) if d.kind == ast::DeclKind::Const => {
                        let defined = self.constant_type(name);

                        self.enum_lit(lit, defined, &d.notes)
                    }
                    _ => self.expr(v),
                },
                None => 0,
            },
        };
        let notes = if self.follows("Code_Declaration", "notes") {
            self.notes(&d.notes.iter().collect::<Vec<_>>())
        } else {
            Vec::new()
        };
        let mut flags = extra_flags;

        if d.kind == ast::DeclKind::Const {
            flags |= decl_flags::IS_CONSTANT;
        }

        if d.as_ {
            flags |= decl_flags::IS_MARKED_AS_AS;
        }

        if matches!(d.value.get(), Some(v) if matches!(v.kind, ast::ExprKind::Uninit)) {
            flags |= decl_flags::IS_UNINITIALIZED;
        }

        let backticked = d.backtick
            || d.names
                .iter()
                .zip(d.backtick_names())
                .any(|(n, &b)| b && n.name == name);

        if backticked {
            flags |= decl_flags::HAS_SCOPE_MODIFIER;
        }

        let mut ty = self.node_type(ty);

        // `name :: (...) { ... }` has the type of its procedure.
        if ty == 0
            && matches!(d.value.get(), Some(v) if matches!(v.kind, ast::ExprKind::Proc(_)))
            && let Some(FieldRef::Ref(header)) = self.r.field(expression, "type")
        {
            ty = header;
        }

        let alignment = self.opt_expr(d.align());
        // Notes after a struct's or an enum's `}` are outside the declaration, as outside the
        // struct or enum.
        let mut span = d.span;

        if !d.notes.is_empty() {
            match d.value.get().map(|v| &v.kind) {
                Some(ast::ExprKind::Struct(lit)) => span.end = lit.span.end,
                Some(ast::ExprKind::Enum(lit)) => span.end = lit.span.end,
                _ => {}
            }
        }

        let mut rec = self.node(RecordTag::CodeDeclaration, node::DECLARATION, span);

        rec.str("name", name.as_str().as_bytes())
            .ptr("type", ty)
            .ptr("type_inst", type_inst)
            .ptr("expression", expression)
            .int("flags", flags)
            .refs("notes", notes);
        rec.ptr("alignment_expression", alignment)
            .int(SyntaxKey::Using, i64::from(d.using))
            .str(
                SyntaxKey::Flags,
                d.flags()
                    .iter()
                    .filter(|flag| flag.name.as_str() != directive::PROGRAM_EXPORT)
                    .chain(
                        d.flags()
                            .iter()
                            .filter(|flag| flag.name.as_str() == directive::PROGRAM_EXPORT),
                    )
                    .map(|flag| format!(" #{}", flag.name))
                    .collect::<String>()
                    .as_bytes(),
            );

        // The name follows the flag it belongs to, which is the last of `Flags`.
        if let Some(name) = d.export_name() {
            rec.int(SyntaxKey::ExportNamed, 1)
                .str(SyntaxKey::ExportName, name);
        }

        if let Some(filter) = d.using_filter() {
            rec.str(SyntaxKey::Filter, Self::filter_syntax(filter).as_bytes());
            let (kind, expression) = self.using_filter(filter);

            rec.int(SyntaxKey::FilterKind, kind)
                .ptr(SyntaxKey::FilterExpression, expression);
        }

        if let Some(tag) = d.union_tag() {
            let tag = self.expr(tag);

            rec.ptr(SyntaxKey::UnionTag, tag);
        }

        if let Some(foreign) = d.foreign() {
            let library = foreign
                .library
                .map_or(0, |name| self.name_ident(name.name, name.span));

            rec.int(SyntaxKey::Foreign, 1)
                .ptr(SyntaxKey::ForeignLibrary, library);

            if let ast::ForeignName::Named(symbol) = &foreign.name {
                rec.str(SyntaxKey::ForeignSymbol, symbol.as_bytes())
                    .int(SyntaxKey::ForeignNamed, 1);
            }
        }

        if statement {
            rec.int("node_flags", node_flags::ALLOWED_BY_CONTEXT);
        }

        self.add(rec)
    }

    /// A top-level declaration with its resolved type.
    pub(super) fn global_decl(
        &mut self,
        d: &ast::Decl,
        index: usize,
        resolved: &Resolved,
        file_private: bool,
    ) -> i64 {
        let name = d.names[index].name;
        let span = d.span;
        let mut alias_expression = None;
        let (ty, expression) = match resolved {
            Resolved::Proc(p)
            | Resolved::Const {
                value: Value::Proc(p),
                ..
            } => {
                let p = *p;
                let c = self.c.as_deref_mut().unwrap();
                let sig = c.signature(p, span).ok();
                let lit = c.proc(p).lit.clone();
                let header = self.proc(&lit, &d.notes, Some((p, sig.clone())), span);

                if let Some(value) = d.value.get()
                    && !matches!(value.kind, ast::ExprKind::Proc(_))
                {
                    alias_expression = Some((header, self.expr(value)));
                }

                let ty = match sig {
                    Some(s) => Some(s.ty),
                    // A polymorphic procedure's type shows `$` where a type variable decides.
                    None if self.c.as_deref().is_some_and(|c| c.proc(p).is_poly) => {
                        self.c.as_deref_mut().map(|c| c.poly_proc_type(p))
                    }
                    None => None,
                };
                (ty, Some(header))
            }
            Resolved::Const {
                value: Value::Type(t),
                ty,
            } => {
                let expression = match d.value.get().map(|v| &v.kind) {
                    Some(ast::ExprKind::Struct(lit)) => {
                        Some(self.struct_lit(lit, Some(*t), name, &d.notes))
                    }
                    Some(ast::ExprKind::Enum(lit)) => Some(self.enum_lit(lit, Some(*t), &d.notes)),
                    _ => None,
                };
                (Some(*ty), expression)
            }
            Resolved::PolyStruct(_) => {
                let expression = match d.value.get().map(|v| &v.kind) {
                    Some(ast::ExprKind::Struct(lit)) => {
                        Some(self.struct_lit(lit, None, name, &d.notes))
                    }
                    _ => None,
                };
                (Some(TypeId::TYPE), expression)
            }
            Resolved::Const {
                ty, ..
            }
            | Resolved::Global {
                ty, ..
            } => (Some(*ty), None),
            _ => (None, None),
        };
        // And `SCOPE_FILE` below a `#scope_file`.
        let scope = decl_flags::IS_GLOBAL
            | if file_private {
                decl_flags::SCOPE_FILE
            } else {
                0
            };
        let declaration = self.decl(d, name, ty, expression, false, scope);

        if let Some((initial, alias)) = alias_expression {
            self.r
                .get_mut(declaration)
                .unwrap()
                .ptr(SyntaxKey::InitialExpression, initial)
                .ptr(SyntaxKey::AliasExpression, alias);
        }

        declaration
    }

    /// The named members of the structs the struct `ty` brings in with `using`, in order.
    fn used_members(&mut self, ty: TypeId, span: Span) -> Vec<(Sym, Span)> {
        let Some(c) = self.c.as_deref_mut() else {
            return Vec::new();
        };
        let Some(owner) = c.ty.types.as_struct(ty) else {
            return Vec::new();
        };

        // A struct nothing used has no fields until it is laid out. One that cannot be has none to list.
        let _ = c.layout_struct(owner, span);
        let types = &c.ty.types;
        let filters = c.ty.using_filters.get(&owner);

        types
            .struct_info(owner)
            .fields
            .iter()
            .enumerate()
            .filter(|(_, field)| field.using)
            .filter_map(|(index, field)| {
                let used = types.pointee(field.ty).unwrap_or(field.ty);

                Some((index, types.as_struct(types.repr_struct(used))?))
            })
            .flat_map(|(index, used)| {
                let fields = types.struct_info(used).fields.iter();

                fields.filter_map(move |field| {
                    let name = field.name?;
                    let name = match filters {
                        Some(filters) => filters.promoted(index, name)?,
                        None => name,
                    };

                    Some((name, field.span))
                })
            })
            .collect()
    }

    /// An enum literal; `external_type` is its type when the declaration resolved to one.
    pub(super) fn enum_lit(
        &mut self,
        lit: &ast::EnumLit,
        defined: Option<TypeId>,
        trailing: &[ast::Note],
    ) -> i64 {
        // From the word `enum` to after its `}`, wherever the literal is written.
        let span = lit.span;
        let notes = if self.follows("Code_Enum", "notes") {
            self.notes(&crate::sema::decl_notes::merged(&lit.notes, trailing))
        } else {
            Vec::new()
        };
        let external = defined
            .filter(|_| self.reads("Code_Enum", "external_type"))
            .filter(|&t| {
                self.c
                    .as_deref()
                    .is_some_and(|c| matches!(c.ty.types.kind(t), TypeKind::Enum(_)))
            })
            .map_or(0, |t| self.ty(t));
        let block = if self.follows("Code_Enum", "block") {
            self.enum_block(&lit.items, span)
        } else {
            0
        };
        let base = lit.base.as_ref().map_or(0, |base| self.type_inst(base));
        let mut rec = self.node(RecordTag::CodeEnum, node::ENUM, span);

        rec.refs("notes", notes)
            .ptr("block", block)
            .ptr("internal_type_inst", base)
            .ptr("external_type", external)
            .int("marked_as_complete", lit.complete as i64)
            .int("marked_as_specified", lit.specified as i64)
            .int("is_flags", lit.flags_enum as i64);
        self.add(rec)
    }

    fn enum_block(&mut self, items: &[ast::EnumItem], span: Span) -> i64 {
        let mut members = Vec::new();
        let statements: Vec<_> = items
            .iter()
            .map(|item| match item {
                ast::EnumItem::Member(member) => {
                    let value = self.opt_expr(member.value.as_ref());
                    let notes = self.notes(&member.notes.iter().collect::<Vec<_>>());
                    let mut rec = self.node(
                        RecordTag::CodeDeclaration,
                        node::DECLARATION,
                        member.value.as_ref().map_or(member.name.span, |value| {
                            member.name.span.to(body_extent(Node::Expr(value)))
                        }),
                    );

                    rec.str("name", member.name.name.as_str().as_bytes())
                        .ptr("expression", value)
                        .refs("notes", notes)
                        .int("flags", decl_flags::IS_CONSTANT);
                    let id = self.add(rec);

                    members.push(id);
                    id
                }
                ast::EnumItem::Insert(value) => {
                    let value = self.expr(value);
                    let mut rec =
                        self.node(RecordTag::CodeDirectiveInsert, node::DIRECTIVE_INSERT, span);

                    rec.ptr("expression", value);
                    self.add(rec)
                }
                ast::EnumItem::Using(using) => {
                    let value = self.expr(&using.value);
                    let (filter_type, filter_expression) = self.using_filter(&using.filter);
                    let mut rec = self.node(RecordTag::CodeUsing, node::USING, span);

                    rec.ptr("expression", value)
                        .int("filter_type", filter_type)
                        .ptr("filter_expression", filter_expression)
                        .str(
                            SyntaxKey::Filter,
                            Self::filter_syntax(&using.filter).as_bytes(),
                        )
                        .int(
                            SyntaxKey::StaticFilter,
                            if filter_expression == 0 {
                                filter_type
                            } else {
                                0
                            },
                        )
                        .str(
                            SyntaxKey::FilterArguments,
                            Self::filter_arguments(&using.filter).as_bytes(),
                        );
                    self.add(rec)
                }
                ast::EnumItem::If {
                    cond,
                    then_items,
                    else_items,
                } => {
                    let condition = self.expr(cond);
                    let then_block = self.enum_block(then_items, span);
                    let else_block = self.enum_block(else_items, span);
                    let mut rec = self.node(RecordTag::CodeIf, node::IF, span);

                    rec.ptr("condition", condition)
                        .ptr("then_block", then_block)
                        .ptr("else_block", else_block)
                        .int("if_flags", if_flags::IS_STATIC);
                    self.add(rec)
                }
            })
            .collect();
        let mut rec = self.node(RecordTag::CodeBlock, node::BLOCK, span);

        rec.refs("members", members)
            .refs("statements", statements)
            .int("block_type", 2);
        self.add(rec)
    }

    /// The type a struct literal defines; a bare descriptor named `name` when it has none of
    /// its own (a polymorphic or anonymous struct).
    fn defined_type(&mut self, defined: Option<TypeId>, name: Sym, polymorphic: bool) -> i64 {
        let known = defined
            .filter(|&t| {
                self.c
                    .as_deref()
                    .is_some_and(|c| matches!(c.ty.types.kind(t), TypeKind::Struct(_)))
            })
            .map_or(0, |t| self.ty(t));

        if known != 0 {
            return known;
        }

        let mut generic = Record::new(RecordTag::TypeInfoStruct);

        generic
            .int("type", 7)
            .str("name", name.as_str().as_bytes())
            .int(
                "nontextual_flags",
                i64::from(polymorphic) * struct_flags::IS_POLYMORPHIC,
            );
        self.r.add(generic)
    }

    /// A struct literal. Without a concrete type (polymorphic structs, anonymous
    /// structs in bodies) `defined_type` is a bare descriptor named `name`.
    pub(super) fn struct_lit(
        &mut self,
        lit: &ast::StructLit,
        defined: Option<TypeId>,
        name: Sym,
        trailing: &[ast::Note],
    ) -> i64 {
        let previous = (self.scope, self.procedure);

        self.procedure = None;

        let at = self.at;

        if let Some(scope) = defined.and_then(|ty| {
            let c = self.c.as_ref()?;
            Some(c.ty.struct_asts.get(&c.ty.types.as_struct(ty)?)?.scope)
        }) {
            self.scope = scope;
            // The members were checked as the struct's, whatever body declares it.
            self.at = Some(Place::root(Unit::Scope(scope)));
        }

        let start = self.sub.len();

        let polymorphic = defined.is_none() && !lit.params.is_empty();

        self.unbound_params += usize::from(polymorphic);

        let block =
            if self.follows_or_lists(("Code_Struct", "block"), lit.body.iter().map(Into::into)) {
                self.imported_members =
                    defined.map_or_else(Vec::new, |ty| self.used_members(ty, lit.span));
                self.block(&lit.body, 2, lit.span)
            } else {
                0
            };

        self.unbound_params -= usize::from(polymorphic);

        let arguments = if lit.params.is_empty()
            || !self.follows_or_lists(
                ("Code_Struct", "arguments_block"),
                lit.params
                    .iter()
                    .flat_map(|p| p.ty.iter().chain(&p.default))
                    .map(Into::into),
            ) {
            0
        } else {
            let header = self.params_header(&lit.params, lit.span);
            let args: Vec<_> = match self.r.field(header, "arguments") {
                Some(FieldRef::List(list)) => list
                    .iter()
                    .filter_map(|item| match item {
                        Item::Ref(id) => Some(id),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let mut rec = self.node(RecordTag::CodeBlock, node::BLOCK, lit.span);

            rec.refs("statements", args).int("block_type", 5);
            self.add(rec)
        };
        let flags = (i64::from(lit.kind == ast::StructKind::Union) * struct_flags::IS_UNION)
            | i64::from(lit.flags.bits().bits())
            | (i64::from(lit.tag.is_some()) * struct_flags::IS_TAGGED);
        let alignment = self.opt_expr(lit.flags.align.as_ref());
        // The value of `#align`: the laid out type's, or the one written as a number.
        let align_value = lit.flags.align.as_ref().map_or(0, |written| {
            let laid_out = defined.and_then(|ty| {
                let types = &self.c.as_ref()?.ty.types;
                let info = types.struct_info(types.as_struct(ty)?);

                (info.layout == LayoutState::Done).then_some(info.align as i64)
            });
            let literal = match &written.kind {
                ast::ExprKind::Int(n, ..) => n.get() as i64,
                _ => 0,
            };

            laid_out.unwrap_or(literal)
        });
        let tag = lit.tag.as_ref().map_or(0, |tag| {
            let ty = tag.ty.as_deref().map_or(0, |ty| self.type_inst(ty));
            let value = tag.value.as_deref().map_or(0, |value| self.expr(value));
            let mut rec = self.node(RecordTag::CodeDeclaration, node::DECLARATION, tag.name.span);

            rec.str("name", tag.name.name.as_str().as_bytes())
                .ptr("type_inst", ty)
                .ptr("expression", value);
            self.add(rec)
        });
        let modify = self.modify_syntax(&lit.modify);
        let notes = if self.follows("Code_Struct", "notes") {
            self.notes(&crate::sema::decl_notes::merged(&lit.notes, trailing))
        } else {
            Vec::new()
        };
        let defined = if self.reads("Code_Struct", "defined_type") {
            self.defined_type(defined, name, !lit.params.is_empty())
        } else {
            0
        };
        let constants = if self.follows("Code_Struct", "constants_block") {
            self.struct_constants(block, lit.span)
        } else {
            0
        };
        let mut rec = self.node(RecordTag::CodeStruct, node::STRUCT, lit.span);

        rec.ptr("block", block)
            .ptr("constants_block", constants)
            .ptr("arguments_block", arguments)
            .ptr(SyntaxKey::Alignment, alignment)
            .int("alignment", align_value)
            .ptr(SyntaxKey::UnionTag, tag)
            .refs("modify_directives", modify)
            .refs("notes", notes)
            .ptr("defined_type", defined)
            .int("textual_flags", flags);
        let id = self.add(rec);
        let sub = self.sub[start..].to_vec();

        if let Some(block) = self.r.get_mut(block) {
            block.ptr("belongs_to_struct", id);
        }

        self.out.structs.push((id, sub));
        (self.scope, self.procedure) = previous;
        self.at = at;
        id
    }

    /// `Code_Struct.constants_block`: the constants among the members of the struct's `block`.
    fn struct_constants(&mut self, block: i64, span: Span) -> i64 {
        let Some(FieldRef::List(members)) = self.r.field(block, "members") else {
            return 0;
        };
        let constants: Vec<i64> = members
            .iter()
            .filter_map(|item| match item {
                Item::Ref(id) => Some(id),
                _ => None,
            })
            .filter(|&id| {
                matches!(
                    self.r.field(id, "flags"),
                    Some(FieldRef::Int(flags)) if flags & decl_flags::IS_CONSTANT != 0
                )
            })
            .collect();

        if constants.is_empty() {
            return 0;
        }

        let mut rec = self.node(RecordTag::CodeBlock, node::BLOCK, span);

        rec.int("block_type", 2)
            .refs("members", constants.clone())
            .refs("statements", constants);
        self.add(rec)
    }
}
