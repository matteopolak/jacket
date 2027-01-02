//! The typed nodes of one frame: a node per expression and statement checked, in one vector, with
//! the children of each by index. A frame's vectors go back to the compiler's pool when it ends,
//! so a compile allocates as many as the most frames it has open at once.
//!
//! Nothing reads the nodes yet: they are recorded to measure what storing them costs.
use std::sync::{Arc, Mutex};

use super::lower::Operand;
use super::{Span, TypeId, Value};
use crate::ir::Val;
use crate::lexer::FloatLiteralPrecision;

/// What checking a node produced: where lowering starts from. A constant that fits is here.
#[expect(dead_code, reason = "lowering is the reader, and is not built yet")]
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) enum Produced {
    Nothing,
    Value(Val),
    Place(Val),
    Int(i32),
    Bool(bool),
    Null,
    /// The bits of a float that is exact as an `f32`.
    Float(u32, FloatLiteralPrecision),
    /// An index into [`Buffers::constants`].
    Constant(u32),
}

/// A node. The nodes of its subtree are the `len - 1` before it, the last child first from the
/// end, so a node needs no list of its children.
#[expect(dead_code, reason = "lowering is the reader, and is not built yet")]
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct Node {
    pub(in crate::sema) span: Span,
    pub(in crate::sema) result: Produced,
    pub(in crate::sema) ty: TypeId,
    pub(in crate::sema) len: u32,
}

#[derive(Debug, Default)]
pub(in crate::sema) struct Buffers {
    pub(in crate::sema) nodes: Vec<Node>,
    pub(in crate::sema) constants: Vec<Value>,
}

/// A frame's buffers between frames. Boxed, so that a frame context stays small to move and
/// taking them again allocates nothing.
#[derive(Debug)]
struct Spare(Box<Buffers>);

/// The compiler's buffers that no frame is using.
#[derive(Clone, Debug, Default)]
pub(crate) struct Pool(Arc<Mutex<Vec<Spare>>>);

impl Pool {
    fn spares(&self) -> std::sync::MutexGuard<'_, Vec<Spare>> {
        // A vector of spares is as good after a panic as before it.
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A frame's buffers and the pool they go back to, from the first node it records.
#[derive(Debug, Default)]
pub(in crate::sema) struct Nodes(Option<(Box<Buffers>, Pool)>);

impl Nodes {
    fn buffers(&mut self, pool: &Pool) -> &mut Buffers {
        let (buffers, _) = self.0.get_or_insert_with(|| {
            let spare = pool.spares().pop();

            (
                spare.map_or_else(Box::default, |spare| spare.0),
                pool.clone(),
            )
        });

        buffers
    }

    /// Where the subtree of the node about to be checked starts.
    pub(in crate::sema) fn open(&mut self, pool: &Pool) -> usize {
        self.buffers(pool).nodes.len()
    }

    /// Finish the node opened at `mark`: the nodes made since are its subtree.
    pub(in crate::sema) fn close(&mut self, mark: usize, span: Span, result: Option<&Operand>) {
        let Some((buffers, _)) = &mut self.0 else {
            return;
        };
        let (ty, result) = match result {
            Some(Operand::Value {
                ty,
                val,
            }) => (*ty, Produced::Value(*val)),
            Some(Operand::Place {
                ty,
                addr,
            }) => (*ty, Produced::Place(*addr)),
            Some(Operand::Const {
                ty,
                value,
                ..
            }) => (*ty, buffers.constant(value)),
            _ => (TypeId::VOID, Produced::Nothing),
        };
        let len = (buffers.nodes.len().saturating_sub(mark) + 1) as u32;

        buffers.nodes.push(Node {
            span,
            result,
            ty,
            len,
        });
    }
}

impl Buffers {
    fn constant(&mut self, value: &Value) -> Produced {
        match value {
            Value::Int(v) if let Ok(v) = i32::try_from(*v) => return Produced::Int(v),
            Value::Bool(v) => return Produced::Bool(*v),
            Value::Null => return Produced::Null,
            Value::Float(v) if f64::from(v.value() as f32).to_bits() == v.value().to_bits() => {
                return Produced::Float((v.value() as f32).to_bits(), v.precision());
            }
            _ => {}
        }

        self.constants.push(value.clone());
        Produced::Constant(self.constants.len() as u32 - 1)
    }
}

impl Drop for Nodes {
    fn drop(&mut self) {
        if let Some((mut buffers, pool)) = self.0.take() {
            buffers.nodes.clear();
            buffers.constants.clear();
            pool.spares().push(Spare(buffers));
        }
    }
}
