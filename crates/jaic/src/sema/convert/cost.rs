//! The cost of an implicit conversion and the offset of a subtype.
use super::classify::Facts;
use crate::diagnostics::Code;
use crate::sema::{Compiler, Diagnostic, Result, Span, TypeId};
use crate::types::{Field, TypeKind};

impl Compiler {
    /// Whether an argument known only by its type fact may convert to `to`, for tools that
    /// resolve a call without the operand itself (`literal`: an untyped literal; `constant`: a
    /// compile-time value). Only a proven mismatch answers `false`: the conversions that depend
    /// on the operand (code quotation, procedure values, auto-dereference, contextual aggregates,
    /// constant arithmetic and one-byte strings) answer `true`.
    pub fn may_convert_argument(
        &mut self,
        from: TypeId,
        literal: bool,
        constant: bool,
        to: TypeId,
    ) -> bool {
        let scalar = |kind: &TypeKind| {
            matches!(
                kind,
                TypeKind::Bool | TypeKind::Int { .. } | TypeKind::Float { .. } | TypeKind::String
            )
        };

        if !scalar(self.ty.types.kind(from)) || !scalar(self.ty.types.kind(to)) {
            return true;
        }

        let number =
            |kind: &TypeKind| matches!(kind, TypeKind::Int { .. } | TypeKind::Float { .. });

        if constant {
            let numeric = number(self.ty.types.kind(from)) && number(self.ty.types.kind(to));

            if (numeric && !literal) || (from == TypeId::STRING && to == TypeId::U8) {
                return true;
            }
        }

        self.implicit_cost(from, literal, to).is_some()
    }

    /// Cost of implicitly converting a value of `from` to `to`, if allowed.
    /// `untyped` marks literals, which convert between numeric types freely.
    pub fn implicit_cost(&mut self, from: TypeId, untyped: bool, to: TypeId) -> Option<u32> {
        self.classify(from, Facts::value(untyped), to)
            .map(|c| c.cost())
    }

    /// Offset of the member of type `to` that struct `from` converts to through `#as`
    /// members, searching nested members too. When several members qualify, this is the
    /// first; `subtype_offset` reports that case.
    pub fn as_offset(&mut self, from: TypeId, to: TypeId) -> Option<u64> {
        self.subtype_members(from, to).first().map(|m| m.offset)
    }

    /// For struct `from` with a direct `#as` member that points to a struct with `to` among its
    /// `#as` bases: the member's offset, its pointer type and the base's offset in
    /// the pointee (`#as buffer: *Buffer` where `Buffer` has `#as using resource: Resource`).
    pub(in crate::sema) fn as_pointer_member(
        &mut self,
        from: TypeId,
        to: TypeId,
    ) -> Option<(u64, TypeId, u64)> {
        let s = self.ty.types.as_struct(from)?;

        self.layout_struct(s, Span::NONE).ok()?;

        let fields = self.ty.types.struct_info(s).fields.clone();

        for field in fields.iter() {
            if !self.ty.types.converts(field) {
                continue;
            }

            let TypeKind::Pointer(pointee) = self.ty.types.kind(field.ty).clone() else {
                continue;
            };

            if pointee == TypeId::VOID {
                continue;
            }

            if let Some(base) = self.as_offset(pointee, to) {
                return Some((field.offset, field.ty, base));
            }
        }

        None
    }

    /// The offset of the member of type `to` that struct `from` converts to, `None` when there
    /// is none, and an error when the nearest such members are more than one.
    pub(in crate::sema) fn subtype_offset(
        &mut self,
        from: TypeId,
        to: TypeId,
        span: Span,
    ) -> Result<Option<u64>> {
        let members = self.subtype_members(from, to);

        if members.len() < 2 {
            return Ok(members.first().map(|m| m.offset));
        }

        let mut d = Diagnostic::new(
            Code::ConvertAmbiguousMember,
            span,
            format!(
                "`{}` has more than one member that converts to `{}`",
                self.ty.types.name(from),
                self.ty.types.name(to)
            ),
        );

        for member in &members {
            d = d.with_note(member.span, format!("`{}` is one", member.path));
        }

        Err(Box::new(
            d.with_help("name the member, as in `value.member`"),
        ))
    }

    /// The nearest members of type `to` that struct `from` converts to through `#as`
    /// members: a member directly in `from` hides those nested deeper, as a direct
    /// field name hides a promoted one.
    fn subtype_members(&mut self, from: TypeId, to: TypeId) -> Vec<Subtype> {
        let Some(s) = self.ty.types.as_struct(from) else {
            return Vec::new();
        };

        if self.layout_struct(s, Span::NONE).is_err() {
            return Vec::new();
        }

        let fields = self.ty.types.struct_info(s).fields.clone();
        let name = |field: &Field| {
            field
                .name
                .map_or_else(|| "_".to_string(), |n| n.to_string())
        };
        let direct: Vec<Subtype> = fields
            .iter()
            .filter(|field| field.ty == to && self.ty.types.converts(field))
            .map(|field| Subtype {
                offset: field.offset,
                path: name(field),
                span: field.span,
            })
            .collect();

        if !direct.is_empty() {
            return direct;
        }

        let mut nearest: Vec<(usize, Subtype)> = Vec::new();

        for field in fields.iter() {
            if !self.ty.types.converts(field) {
                continue;
            }

            for inner in self.subtype_members(field.ty, to) {
                let depth = inner.path.matches('.').count();

                if nearest.first().is_some_and(|(d, _)| *d < depth) {
                    continue;
                }

                if nearest.first().is_some_and(|(d, _)| *d > depth) {
                    nearest.clear();
                }

                nearest.push((
                    depth,
                    Subtype {
                        offset: field.offset + inner.offset,
                        path: format!("{}.{}", name(field), inner.path),
                        span: inner.span,
                    },
                ));
            }
        }

        nearest.into_iter().map(|(_, member)| member).collect()
    }
}

/// A member a struct converts to: where it is, the member path to it and its declaration.
struct Subtype {
    offset: u64,
    path: String,
    span: Span,
}
