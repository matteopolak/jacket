//! The data a struct declaration is read into: sources, member aliases, field items and `using` filters.
use crate::ast::ExprKind as E;
use crate::few::Few;
use crate::sema::value::PolyStructId;
use crate::sema::{Arc, HashMap, InstanceKeyValue, ScopeId, Span, Sym, TypeId, Value, ast};
use crate::types::{Field, StructId};

/// Where a struct's fields come from.
#[derive(Clone)]
pub struct StructSource {
    pub lit: Arc<ast::StructLit>,
    /// Whether the body declares a `using` field, and a `using` constant. A member lookup that
    /// finds nothing asks for both, so they are not looked for in the body each time.
    pub using_fields: bool,
    pub using_constants: bool,
    /// Body scope (constants, `#this`, polymorphic bindings).
    pub scope: ScopeId,
    /// Field declarations evaluated in their own scopes (the synthesized `#Context`).
    pub extra: Vec<(Arc<ast::Decl>, ScopeId)>,
    /// Initializer of each laid-out field, with the scope to evaluate it in.
    pub inits: Vec<(Option<ast::Expr>, ScopeId)>,
    /// Expanded default assignments, in source order and their lexical scopes.
    pub overrides: Vec<(ast::Stmt, ScopeId)>,
}

pub struct PolyStruct {
    pub name: Sym,
    pub lit: Arc<ast::StructLit>,
    pub scope: ScopeId,
    pub instances: HashMap<Vec<InstanceKeyValue>, TypeId>,
    /// Parameters fixed by `#bake_arguments`: constants of every instance.
    pub baked: Vec<(Sym, Value, TypeId)>,
    /// For `#bake_arguments S(...)`: the struct baked from. Instances are
    /// instances of the origin (`Mat4(f32)` is `Matrix(f32, 4, 4)`).
    pub origin: Option<PolyStructId>,
}

/// Names of a struct that stand for members reached through a path of its fields
/// (`using,only(width, height) texture.desc;`).
#[derive(Clone, Debug)]
pub struct MemberAlias {
    /// Field names from the struct to the member whose members are reused.
    pub path: Vec<Sym>,
    pub filter: ast::UsingFilter,
}

impl MemberAlias {
    /// The member of the target that `name` stands for, if the filter lets it through.
    pub(crate) fn target_name(&self, name: Sym) -> Option<Sym> {
        match &self.filter {
            ast::UsingFilter::None | ast::UsingFilter::NoParameters => Some(name),
            ast::UsingFilter::Only(names) => names.iter().any(|n| n.name == name).then_some(name),
            ast::UsingFilter::Except(names) => {
                (!names.iter().any(|n| n.name == name)).then_some(name)
            }
            ast::UsingFilter::Map(pairs) => pairs
                .iter()
                .find(|(new, _)| new.name == name)
                .map(|(_, old)| old.name),
            ast::UsingFilter::Computed {
                ..
            } => None,
        }
    }
}

/// The names of a member path expression (`a.b.c`), or `None`.
pub(super) fn member_path(e: &ast::Expr) -> Option<Vec<Sym>> {
    match &e.kind {
        E::Ident(name) => Some(vec![*name]),
        E::Member(base, field) => {
            let mut path = member_path(base)?;

            path.push(field.name);
            Some(path)
        }
        _ => None,
    }
}

/// The span of each name in a member path expression, in `member_path`'s order.
pub(super) fn member_path_spans(e: &ast::Expr) -> Vec<Span> {
    match &e.kind {
        E::Member(base, field) => {
            let mut spans = member_path_spans(base);

            spans.push(field.span);
            spans
        }
        _ => vec![e.span],
    }
}

/// One step of a member path through `using` fields.
#[derive(Clone, Copy, Debug)]
pub enum PathStep {
    Offset(u64),
    /// Load a pointer stored at the current address (`using p: *T`).
    Deref,
    /// The address reached so far is below the alignment of the member there.
    UnderAligned,
}

/// A member's path (one step for a field of the struct itself), type and field.
pub(super) type MemberResolution = (Few<PathStep>, TypeId, Option<(StructId, usize)>);

pub(super) struct FieldDecl {
    pub(super) name: Option<Sym>,
    pub(super) ty: TypeId,
    pub(super) using: bool,
    pub(super) as_: bool,
    pub(super) notes: Vec<ast::Note>,
    pub(super) span: Span,
    pub(super) init: Option<ast::Expr>,
    pub(super) scope: ScopeId,
    pub(super) align: Option<u64>,
    /// `using,only(...)` / `using,except(...)` on a `using` member.
    pub(super) filter: Option<ast::UsingFilter>,
}

/// A struct's members as its body declares them, with `#if` and `#insert` expanded and declared
/// types resolved: known before its storage is laid out, which may need other structs.
pub(crate) struct StructMembers {
    pub(in crate::sema) fields: Vec<MemberField>,
    pub(super) aliases: Vec<MemberAlias>,
}

pub(in crate::sema) struct MemberField {
    pub(in crate::sema) name: Option<Sym>,
    pub(in crate::sema) ty: TypeId,
    pub(in crate::sema) using: bool,
    pub(super) filter: ast::UsingFilter,
}

impl StructMembers {
    pub(super) fn of(items: &[FieldItem]) -> Self {
        let mut members = StructMembers {
            fields: Vec::new(),
            aliases: Vec::new(),
        };

        for item in items {
            match item {
                FieldItem::Field(d) => members.fields.push(MemberField {
                    name: d.name,
                    ty: d.ty,
                    using: d.using,
                    filter: d.filter.clone().unwrap_or(ast::UsingFilter::None),
                }),
                FieldItem::Alias(alias) => members.aliases.push(alias.clone()),
                _ => {}
            }
        }

        members
    }
}

/// The field items of a struct whose members are collected and whose storage is not laid out
/// yet: layout takes them, so `#insert` and `#if` in the body run once.
pub(crate) struct CollectedFields(pub(super) Vec<FieldItem>);

pub(super) enum FieldItem {
    Default(ast::Stmt, ScopeId),
    Declaration(ScopeId, Arc<ast::Decl>),
    Field(FieldDecl),
    /// `using,only(a, b) field.inner;`: names reached through a path of members.
    Alias(MemberAlias),
    /// `#place f;`: following fields start at `f`'s offset (`f` may be a path, `a.b`).
    Place(Vec<Sym>, Vec<Span>, Span),
    /// `#overlay(f)`: the next field shares `f`'s storage (`f` may be a path, `a.b`).
    Overlay(Vec<Sym>, Vec<Span>, Span),
}

/// An offset depends on at most one other offset: align(dependency + addend).
/// Field nodes keep declaration indices; cursor nodes express sequential storage separately.
#[derive(Clone, Copy)]
pub(super) struct OffsetNode {
    pub(super) dependency: Option<usize>,
    pub(super) addend: u64,
    pub(super) align: u64,
    pub(super) span: Span,
}


pub(super) enum LayoutItem {
    Field(usize),
    Place(Vec<Sym>, Vec<Span>, Span),
    Overlay(Vec<Sym>, Vec<Span>, Span),
}

#[derive(Clone)]
pub(in crate::sema) enum FieldUsing {
    Declaration(ScopeId, Arc<ast::Decl>),
    Inline(TypeId, ast::UsingFilter),
}

/// The `using,only(...)`/`using,except(...)` filters of a struct's fields, by field index.
#[derive(Default)]
pub(in crate::sema) struct UsingFilters(Vec<(usize, ast::UsingFilter)>);

impl UsingFilters {
    /// Record the filter of field `index`; fields are visited in order.
    pub(super) fn push(&mut self, index: usize, filter: ast::UsingFilter) {
        debug_assert!(self.0.last().is_none_or(|(last, _)| *last < index));
        self.0.push((index, filter));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn get(&self, index: usize) -> Option<&ast::UsingFilter> {
        let at = self.0.binary_search_by_key(&index, |(i, _)| *i).ok()?;
        Some(&self.0[at].1)
    }

    /// What the member `name` of the `using` field `index` is called in the struct that uses it:
    /// `None` when the filter leaves it out. The inverse of [`Self::target`].
    pub(in crate::sema) fn promoted(&self, index: usize, name: Sym) -> Option<Sym> {
        match self.get(index) {
            Some(ast::UsingFilter::Map(pairs)) => pairs
                .iter()
                .find(|(_, old)| old.name == name)
                .map(|(new, _)| new.name),
            _ => self.target(index, name),
        }
    }

    /// The name to look up in the `using` field `index` for the promoted `name`: `name` itself
    /// when the field has no filter, the name after the filter's renames, or `None` when the
    /// filter hides it.
    pub(super) fn target(&self, index: usize, name: Sym) -> Option<Sym> {
        match self.get(index) {
            Some(filter) => crate::sema::using::filter_target(filter, name),
            None => Some(name),
        }
    }
}

/// Candidate fields for a promoted name, applying each embedding's filter.
pub(super) fn using_candidates(
    fields: &[Field],
    filters: &UsingFilters,
    name: Sym,
) -> Vec<(TypeId, u64, Sym)> {
    fields
        .iter()
        .enumerate()
        .filter_map(|(index, field)| {
            if !field.using {
                return None;
            }

            let target = filters.target(index, name)?;
            Some((field.ty, field.offset, target))
        })
        .collect()
}
