//! The typed nodes of one frame: a node per expression and statement checked, in one vector, with
//! the children of each by index. A frame's vectors go back to a pool when it ends, so a build
//! allocates as many as the most frames it has open at once.
//!
//! Nothing reads the nodes yet: they are recorded to measure what storing them costs.
use std::cell::RefCell;

use super::lower::Operand;
use super::{Span, TypeId, Value};
use crate::ir::Val;

/// A node of the frame it was made in.
#[expect(dead_code, reason = "lowering is the reader, and is not built yet")]
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct NodeId(pub(in crate::sema) u32);

/// What checking a node produced: where lowering starts from.
#[expect(dead_code, reason = "lowering is the reader, and is not built yet")]
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) enum Produced {
    Nothing,
    Value(Val),
    Place(Val),
    /// An index into [`Buffers::constants`].
    Constant(u32),
}

#[expect(dead_code, reason = "lowering is the reader, and is not built yet")]
#[derive(Clone, Copy, Debug)]
pub(in crate::sema) struct Node {
    pub(in crate::sema) span: Span,
    pub(in crate::sema) result: Produced,
    pub(in crate::sema) ty: TypeId,
    /// Where its children are in [`Buffers::children`].
    pub(in crate::sema) first_child: u32,
    pub(in crate::sema) children: u32,
}

#[derive(Debug, Default)]
pub(in crate::sema) struct Buffers {
    pub(in crate::sema) nodes: Vec<Node>,
    pub(in crate::sema) children: Vec<NodeId>,
    pub(in crate::sema) constants: Vec<Value>,
    /// The finished nodes whose parent is still being checked.
    open: Vec<NodeId>,
}

/// A frame's buffers between frames. Boxed, so that a frame context stays small to move and
/// taking them again allocates nothing.
struct Spare(Box<Buffers>);

thread_local! {
    static POOL: RefCell<Vec<Spare>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug, Default)]
pub(in crate::sema) struct Nodes(Option<Box<Buffers>>);

impl Nodes {
    fn buffers(&mut self) -> &mut Buffers {
        self.0.get_or_insert_with(|| {
            POOL.with_borrow_mut(Vec::pop)
                .map_or_else(Box::default, |spare| spare.0)
        })
    }

    /// Where the children of the node about to be checked start.
    pub(in crate::sema) fn open(&mut self) -> usize {
        self.buffers().open.len()
    }

    /// Finish the node opened at `mark`: the nodes made since are its children.
    pub(in crate::sema) fn close(&mut self, mark: usize, span: Span, result: Option<&Operand>) {
        let buffers = self.buffers();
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
            }) => {
                buffers.constants.push(value.clone());

                (*ty, Produced::Constant(buffers.constants.len() as u32 - 1))
            }
            _ => (TypeId::VOID, Produced::Nothing),
        };
        let mark = mark.min(buffers.open.len());
        let first_child = buffers.children.len() as u32;
        let children = (buffers.open.len() - mark) as u32;

        buffers.children.extend(buffers.open.drain(mark..));
        buffers.open.push(NodeId(buffers.nodes.len() as u32));
        buffers.nodes.push(Node {
            span,
            result,
            ty,
            first_child,
            children,
        });
    }
}

impl Drop for Nodes {
    fn drop(&mut self) {
        if let Some(mut buffers) = self.0.take() {
            buffers.nodes.clear();
            buffers.children.clear();
            buffers.constants.clear();
            buffers.open.clear();
            // Dropped at the end of a thread, the pool may be gone already.
            let _ = POOL.try_with(|pool| pool.borrow_mut().push(Spare(buffers)));
        }
    }
}
