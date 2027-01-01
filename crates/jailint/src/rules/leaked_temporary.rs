//! `leaked_temporary`: `if sprint("%", n) == "7"` allocates a string nothing ever frees.
//!
//! A checked procedure body can return memory the caller owns. When the
//! call is used only where its value is read and then dropped, there is no name to free it
//! through, so the memory is leaked on every execution.
//!
//! ```jai
//! if sprint("%", n) == "7" { ... }      // compared, then lost
//! length := join(a, b).count;           // length read, string lost
//! print("%\n", sprint("%", n));         // printed, then lost
//! ```
//!
//! Fires on a call with an inferred owned result that is, directly:
//!
//! - an operand of `==`, `!=`, `<`, `<=`, `>` or `>=`;
//! - the receiver of `.count` or of an index (`x()[i]`);
//! - an argument, other than the format string, of a call of a `@PrintLike` procedure.
//!
//! Anything else (storing it, passing it to some other call, returning it) may hand it on. The
//! rule stays quiet in a procedure that changes the allocator (`push_context`, assigning
//! `context`, a macro call such as `push_allocator`, `#insert`) and for a call that carries a
//! `,,` context change, since the memory may then be temporary. Fix it by keeping the value in
//! a local and freeing it (`defer free(s);`), or by using a temporary-storage procedure such as
//! `tprint`.
use jaic::ast::walk::Node;
use jaic::ast::{BinOp, Expr, ExprKind as E};

use super::leaked_allocation::ChangesAllocator;
use super::{calls_noted, effects, finding};
use crate::Finding;
use crate::syntax::Cx;
use crate::walk::{At, Kind, Rule, Whole};

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo<super::Check> = super::RuleInfo {
    name: "leaked_temporary",
    check: super::Check::nodes::<LeakedTemporary>(),
    scope: super::Scope::Procedure,
};

#[derive(Default)]
struct LeakedTemporary {
    allocator: ChangesAllocator,
}

impl Rule for LeakedTemporary {
    type Code = Whole;

    const ON: &'static [Kind] = &[Kind::Call];

    fn node<'a>(&mut self, at: &At<'_, 'a>, node: Node<'a>, out: &mut Vec<Finding>) {
        let cx = at.cx;
        let Node::Expr(e) = node else {
            return;
        };
        let E::Call {
            callee,
            args,
            ..
        } = &e.kind
        else {
            return;
        };

        if args.iter().any(|a| a.context) || !effects::owned_return(cx, callee, args) {
            return;
        }

        let Some(how) = transient_use(cx, e, at.up) else {
            return;
        };

        if self.allocator.in_procedure(at) {
            return;
        }

        let name = cx.whole_src(callee).trim();

        out.push(finding(
            e.span,
            format!("the memory `{name}` allocates is {how} and never freed"),
            Some(
                "keep it in a local and `defer free` it, or use a temporary-storage \
                 procedure such as `tprint`"
                    .into(),
            ),
        ));
    }
}

/// How the call `e` (whose ancestors are `chain`) is used, when that drops it at once.
fn transient_use(cx: &Cx, e: &Expr, chain: &[Node<'_>]) -> Option<&'static str> {
    let Some(Node::Expr(parent)) = chain.last() else {
        return None;
    };

    match &parent.kind {
        E::Binary(BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge, ..) => {
            Some("only compared")
        }
        E::Member(base, name, _) if base.span == e.span && name.name.as_str() == "count" => {
            Some("only measured")
        }
        E::Index(base, _) if base.span == e.span => Some("only indexed"),
        E::Call {
            callee,
            args,
            ..
        } if args.iter().skip(1).any(|a| a.value.span == e.span)
            && calls_noted(cx, callee, "PrintLike") =>
        {
            Some("only printed")
        }
        _ => None,
    }
}
