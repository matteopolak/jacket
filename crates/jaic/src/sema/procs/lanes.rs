//! The vector operation a `@Lanes("op")` procedure is (`ir::LaneSpec`), which the interpreter
//! answers itself (`Hook::Lanes`).
use super::Signature;
use crate::diagnostics::Code;
use crate::sema::{Compiler, LANES_NOTE, ProcId, Result, Span, TypeId, err, ir};
use crate::types::{ArrayKind, TypeKind};

impl Compiler {
    /// The spec of procedure `id` when it has a `@Lanes("op")` note. The lanes come from its
    /// parameter and result types: the first of them that is a struct holding one array of
    /// lanes, as `Vector` and `Mask` do. A second operand that is not such a struct is the
    /// scalar the operation applies to every lane.
    pub(super) fn lane_spec(
        &mut self,
        id: ProcId,
        sig: &Signature,
        ir_sig: &ir::Sig,
        span: Span,
    ) -> Result<Option<ir::LaneSpec>> {
        let Some(name) = self.proc_note_string(id, LANES_NOTE) else {
            return Ok(None);
        };
        let Some(op) = ir::LaneOp::named(&name) else {
            return err(
                Code::CallUnknownIntrinsic,
                span,
                format!("`@{LANES_NOTE}` names no vector operation `{name}`"),
            );
        };
        let mut operands = sig.params.iter().map(|p| p.ty);
        let lanes = operands
            .clone()
            .chain(sig.returns.iter().copied())
            .find_map(|ty| self.lane_layout(ty, span));
        let scalar = operands
            .nth(1)
            .is_some_and(|ty| self.lane_layout(ty, span).is_none());
        let spec =
            lanes.and_then(|(kind, size, count)| ir::LaneSpec::new(op, kind, size, count, scalar));

        // The interpreter takes the operands from the end of the call's arguments.
        let (vectors, scalar, to_memory) = spec.map_or((0, false, true), |s| s.operands());
        let operands = vectors + usize::from(scalar) + usize::from(to_memory);
        let fits = ir_sig.params.len() == usize::from(sig.has_context) + operands
            && ir_sig.returns.len() == usize::from(!to_memory);

        match spec.filter(|_| fits) {
            Some(spec) => Ok(Some(spec)),
            None => err(
                Code::CallUnknownIntrinsic,
                span,
                format!("`@{LANES_NOTE}(\"{name}\")` does not fit the lanes of this procedure"),
            ),
        }
    }

    /// The kind, size and count of the lanes of `ty`, when it is a struct whose only member is
    /// an array of them.
    fn lane_layout(&mut self, ty: TypeId, span: Span) -> Option<(ir::LaneKind, u8, u8)> {
        let TypeKind::Struct(id) = *self.ty.types.kind(ty) else {
            return None;
        };
        let fields = self.ty.types.struct_info(id).fields.clone();
        let [field] = &*fields else {
            return None;
        };
        let TypeKind::Array {
            elem,
            kind: ArrayKind::Fixed(count),
        } = *self.ty.types.kind(field.ty)
        else {
            return None;
        };
        let kind = match *self.ty.types.kind(self.ty.types.repr(elem)) {
            TypeKind::Int {
                signed: true, ..
            } => ir::LaneKind::Signed,
            TypeKind::Int {
                signed: false, ..
            } => ir::LaneKind::Unsigned,
            TypeKind::Float {
                ..
            } => ir::LaneKind::Float,
            _ => return None,
        };
        let size = self.size_of(elem, span).ok()?;

        Some((kind, u8::try_from(size).ok()?, u8::try_from(count).ok()?))
    }
}
