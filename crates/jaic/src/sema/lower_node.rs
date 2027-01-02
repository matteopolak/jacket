//! Lowering what checking just recorded, while checking still emits the rest of the body: code
//! must keep the order it was checked in. One walk after the body takes this module's place.
use super::Compiler;
use super::lower::FnCtx;
use super::nodes::{Conversion, NodeId, Operation, Scalar};
use crate::ir::{self, Ty, Val};

impl Compiler {
    /// Record that the parent of `operand` converts its value `v`, and emit that.
    pub(super) fn lower_conversion(
        &mut self,
        f: &mut FnCtx,
        operand: NodeId,
        conversion: Conversion,
        v: Val,
    ) -> Val {
        f.nodes.convert(&self.node_pool, operand, conversion);

        match conversion {
            Conversion::Test(truth) => truth.emit(&mut f.b, v),
        }
    }

    /// Record that the node being checked does `operation` on `x` and `y` (one operand: twice
    /// `x`), and emit that.
    pub(super) fn lower_operation(
        &mut self,
        f: &mut FnCtx,
        operation: Scalar,
        (x, y): (Val, Val),
    ) -> Val {
        f.nodes
            .operate(&self.node_pool, Operation::Scalar(operation));

        match operation {
            Scalar::Unary(op, t) => f.b.un(op, t, x),
            Scalar::Not => {
                let one = f.b.iconst(Ty::I8, 1);

                f.b.bin(ir::BinOp::Xor, Ty::I8, x, one)
            }
            Scalar::Binary(operation) => operation.emit(f, (x, y)),
        }
    }
}
