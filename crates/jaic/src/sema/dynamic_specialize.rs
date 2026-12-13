//! `#dynamic_specialize P(n = count)`: compile-time code instantiates a polymorphic struct with
//! the values its arguments have when it runs, not with constants.
//!
//! The arguments are stored side by side on the stack and the instruction waits for the compiler
//! (`Interp::request_specialization`), as a call waits for a body: the compiler reads the values
//! back, instantiates the struct as `P(n = ...)` written with those values would, and resumes the
//! run with the `Type`. Equal values give the same type.
use super::lower::{FnCtx, Operand, Origin};
use super::value::PolyStructId;
use super::{Compiler, Diagnostic, Result, ScopeId, Span, Sym, TypeId, ast, err, ir};
use crate::diagnostics::Code;

/// One `#dynamic_specialize` in lowered code.
pub(crate) struct Specialization {
    ps: PolyStructId,
    /// Each argument's name as written, its type and its offset in the stored block.
    args: Vec<(Option<Sym>, TypeId, u64)>,
    span: Span,
}

impl Compiler {
    /// Checks `#dynamic_specialize callee(args)`: stores the arguments and emits the instruction
    /// that gives the instance's `Type` when compile-time code runs it.
    pub(super) fn check_dynamic_specialize(
        &mut self,
        f: &mut FnCtx,
        scope: ScopeId,
        callee: &ast::Expr,
        args: &[ast::Arg],
        span: Span,
    ) -> Result<Operand> {
        let ps = match self.check_expr(f, scope, callee, None)? {
            Operand::PolyStruct(ps) => ps,
            other => {
                return err(
                    Code::CallDynamicSpecialize,
                    callee.span,
                    format!(
                        "#dynamic_specialize needs a polymorphic struct, found {}",
                        self.describe(&other)
                    ),
                );
            }
        };
        let mut values = Vec::new();
        let (mut size, mut align) = (0u64, 1u64);

        for (i, arg) in args.iter().enumerate() {
            let name = arg.name.map(|n| n.name);
            // A parameter type that does not depend on the others converts the argument, as it
            // would a constant one; `x: $T` takes the argument's own type.
            let declared = self
                .poly_struct_param_type(ps, i, name)
                .filter(|&t| t != TypeId::VOID);
            let op = self.check_expr(f, scope, &arg.value, declared)?;
            let op = match declared {
                Some(t) => self.convert(f, op, t, &arg.value)?,
                None => op,
            };
            let (ty, val) = self.rvalue(f, op, arg.value.span)?;
            let a = self.align_of(ty, arg.value.span)?;
            let offset = size.next_multiple_of(a);

            size = offset + self.size_of(ty, arg.value.span)?;
            align = align.max(a);
            values.push((name, ty, val, offset));
        }

        let block = f.b.alloca(size.max(1), align);

        for &(_, ty, val, offset) in &values {
            let at = f.b.ptr_offset(block, offset);

            self.store_value(f, ty, at, val, span)?;
        }

        let site = self.ct.specializations.len() as u32;

        self.ct.specializations.push(Specialization {
            ps,
            args: values.iter().map(|&(n, ty, _, at)| (n, ty, at)).collect(),
            span,
        });
        let ty = self.ir_ty(TypeId::TYPE).expect("Type is a pointer");
        let v =
            f.b.intrinsic(ir::Intrinsic::DynamicSpecialize(site), vec![block], &[ty]);

        Ok(Operand::Value {
            ty: TypeId::TYPE,
            val: v.get(0),
        })
    }

    /// The interpreter address of the descriptor of the instance `site` makes from the values
    /// stored at `args`.
    pub(super) fn specialize(&mut self, site: u32, args: u64) -> Result<u64> {
        let Specialization {
            ps,
            args: params,
            span,
        } = &self.ct.specializations[site as usize];
        let (ps, span, params) = (*ps, *span, params.clone());
        let mut operands = Vec::new();

        for (name, ty, offset) in params {
            let op = match self.read_value(args + offset, ty, span)? {
                super::Value::Type(t) => Operand::Type(t),
                value => Operand::Const {
                    ty,
                    value,
                    untyped: false,
                    origin: Origin::Computed,
                },
            };

            operands.push((name, op));
        }

        let ty = self.instantiate_struct(ps, operands, span)?;
        let info = self.type_info_global(ty, span)?;

        self.ct
            .interp
            .global_addr(&self.out.program, info)
            .map_err(|t| {
                Box::new(Diagnostic::new(
                    Code::CompileTimeTrap,
                    span,
                    t.into_message(),
                ))
            })
    }
}
