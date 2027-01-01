//! The vector operation a procedure is (`ir::LaneSpec`), read from its body. The interpreter
//! answers a call of such a procedure itself (`Hook::Lanes`), on the vectors in memory, without
//! entering the body.
//!
//! A procedure is a vector operation when its body is exactly one loop over the lanes of its
//! result, writing one element-wise operation of the lanes of its parameters (and nothing else):
//!
//! ```jai
//! add :: (a: Vector($T, $N), b: Vector(T, N)) -> Vector(T, N) #no_aoc {
//!     result: Vector(T, N) = ---;
//!     for 0..N - 1 result.lanes[it] = a.lanes[it] + b.lanes[it];
//!     return result;
//! }
//! ```
//!
//! `+ - *`, `& | ^`, `~`, the lesser or greater of two lanes (`ifx a < b then a else b`), a
//! comparison written as `ifx a == b then ~cast(type_of(result.lanes[0])) 0 else 0` (a mask lane
//! is all ones or all zeros) and a splat of a scalar parameter are read this way, for any struct
//! whose one member is a fixed array of integers or floats.
//!
//! A mask reduction is read the same way: the `u64` that is the or (or the and) of the lanes of
//! a mask of fewer than eight bytes, or of the eight-byte words a larger one is copied into
//! (`reduce_or_lanes`, `reduce_and_lanes`), and the bit per lane of a mask (`to_bits`). A static
//! `#if` in the body counts as the branch it takes.
//!
//! Anything else, a loop that stops short or a body that does more, runs as written.
use super::Signature;
use crate::ast::{self, AssignOp, BinOp, DeclKind, ExprKind, ForOver, StmtKind, UnOp};
use crate::intern::Sym;
use crate::sema::{Compiler, ProcId, ScopeId, TypeId, Value, ir, scope};
use crate::types::{ArrayKind, TypeKind};

/// How many there are of what a body counts, as written.
enum Count<'a> {
    /// Lanes: the `count` of `for 0..count - 1`.
    Lanes(&'a ast::Expr),
    /// Words of eight bytes: the length of the array a mask is copied into.
    Words(&'a ast::Expr),
}

/// What a body that is one loop over the lanes does.
struct Shape<'a> {
    op: ir::LaneOp,
    /// How many parameters the lanes are read from.
    vectors: usize,
    count: Count<'a>,
}

/// The kind, size and count of the lanes of a type, and the type of one lane.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Lanes {
    kind: ir::LaneKind,
    size: u8,
    count: u8,
    elem: TypeId,
}

impl Lanes {
    fn bytes(self) -> usize {
        usize::from(self.size) * usize::from(self.count)
    }
}

impl Compiler {
    /// Whether a procedure with this signature may be a vector operation: it takes and gives
    /// lanes, takes lanes and gives a `u64`, or gives lanes from one scalar. Only the types are
    /// read, so naming a procedure costs nothing and runs no code; `read_lane_candidates` reads
    /// the body of each that passes.
    pub(super) fn lane_candidate(&mut self, sig: &Signature, ir_sig: &ir::Sig) -> bool {
        let [returned] = &sig.returns[..] else {
            return false;
        };
        let result = self.lane_layout(*returned);

        if result.is_none() && *returned != TypeId::U64 {
            return false;
        }

        let operands = sig.params.len();
        let scalars = sig
            .params
            .iter()
            .filter(|p| self.lane_layout(p.ty).is_none())
            .count();
        // A splat is one scalar and nothing else; every other operation takes lanes only.
        let shaped = if scalars == 0 {
            operands > 0
        } else {
            scalars == 1 && operands == 1 && result.is_some()
        };

        shaped
            && ir_sig.params.len() <= usize::from(sig.has_context) + operands + 1
            && ir_sig.returns.len() <= 1
    }

    /// Reads the body of each procedure `lane_candidate` passed since the last call, and marks
    /// those that are vector operations: the interpreter answers their calls, and a backend
    /// with vector instructions gets one in place of the loop. Called where compiled code is
    /// about to run, and before a backend takes the program.
    /// Counting the lanes of some can run code, which must not happen inside a body being
    /// lowered: if that body then has to be tried again, the procedures it made are dropped and
    /// the code it lowered keeps calling them. The candidates wait for a run outside every body.
    pub(in crate::sema) fn read_lane_candidates(&mut self) {
        if self.pr.lowering_depth > 0 {
            return;
        }

        for (id, func) in std::mem::take(&mut self.pr.lane_candidates) {
            let span = self.proc(id).span;
            let Ok(sig) = self.signature(id, span) else {
                continue;
            };
            let Ok(ir_sig) = self.ir_sig(sig.ty, span) else {
                continue;
            };
            let Some(spec) = self.lane_spec(id, &sig, &ir_sig) else {
                continue;
            };
            let i = func.0 as usize;
            let library = self.is_library_file(span.file);

            self.pr.lane_procs.push(ir::LaneProc {
                func,
                spec,
                library,
            });

            if self.ct.interp.hooks.len() <= i {
                self.ct.interp.hooks.resize(i + 1, None);
            }

            self.ct.interp.hooks[i] = Some(crate::interp::Hook::Lanes(spec.pack()));
        }
    }

    /// The vector operation procedure `id` is, if its body is one loop over the lanes. The lanes
    /// come from its parameter and result types, which must all be the same lanes (a comparison
    /// gives integer lanes of the same size).
    fn lane_spec(&mut self, id: ProcId, sig: &Signature, ir_sig: &ir::Sig) -> Option<ir::LaneSpec> {
        let [returned] = &sig.returns[..] else {
            return None;
        };
        let result = self.lane_layout(*returned);

        let lit = self.proc(id).lit.clone();
        let stmts = self.taken_stmts(sig.scope, &lit.body()?.stmts)?;
        let shape = lane_shape(&lit, &stmts)?;
        let operands: Vec<Option<Lanes>> =
            sig.params.iter().map(|p| self.lane_layout(p.ty)).collect();
        let lanes = if shape.op == ir::LaneOp::Splat {
            // The one runtime parameter is the scalar, of the lane's type.
            let [scalar] = &sig.params[..] else {
                return None;
            };
            let result = result?;
            let same = self.ty.types.repr(scalar.ty) == self.ty.types.repr(result.elem);

            same.then_some(result)?
        } else {
            let first = operands.first().copied().flatten()?;
            let same =
                operands.len() == shape.vectors && operands.iter().all(|l| *l == Some(first));

            same.then_some(first)?
        };

        let counted = match shape.count {
            Count::Lanes(count) => self.lane_count(sig.scope, count)? == usize::from(lanes.count),
            Count::Words(count) => {
                lanes.bytes() >= 8
                    && lanes.bytes() % 8 == 0
                    && self.lane_count(sig.scope, count)? == lanes.bytes() / 8
            }
        };
        let fits = match shape.op {
            ir::LaneOp::ReduceOr | ir::LaneOp::ReduceAnd | ir::LaneOp::ToBits => {
                // The lanes are taken as unsigned. A loop over the lanes of a reduction is the
                // operation only on what the interpreter reads lane by lane: less than a word.
                let by_lane = matches!(shape.count, Count::Lanes(_));

                result.is_none()
                    && lanes.kind == ir::LaneKind::Unsigned
                    && (!by_lane || shape.op == ir::LaneOp::ToBits || lanes.bytes() < 8)
            }
            ir::LaneOp::Eq
            | ir::LaneOp::Ne
            | ir::LaneOp::Lt
            | ir::LaneOp::Le
            | ir::LaneOp::Gt
            | ir::LaneOp::Ge => result.is_some_and(|r| {
                r.size == lanes.size && r.count == lanes.count && r.kind != ir::LaneKind::Float
            }),
            ir::LaneOp::Add | ir::LaneOp::Sub | ir::LaneOp::Mul => {
                // Overflow checks trap in a loop and not in the operation the interpreter runs.
                let traps =
                    lanes.kind != ir::LaneKind::Float && !lit.header.flags.checks_off().no_aoc();

                result == Some(lanes) && !traps
            }
            _ => result == Some(lanes),
        };

        if !counted || !fits {
            return None;
        }

        let spec = ir::LaneSpec::new(shape.op, lanes.kind, lanes.size, lanes.count, false)?;
        // The interpreter takes the operands from the end of the call's arguments.
        let (vectors, scalar, to_memory) = spec.operands();
        let operands = vectors + usize::from(scalar) + usize::from(to_memory);
        let fits = ir_sig.params.len() == usize::from(sig.has_context) + operands
            && ir_sig.returns.len() == usize::from(!to_memory);

        fits.then_some(spec)
    }

    /// The lanes of `ty`, when it is a struct whose only member is an array of them.
    fn lane_layout(&mut self, ty: TypeId) -> Option<Lanes> {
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
        let size = self.size_of(elem, crate::source::Span::NONE).ok()?;

        Some(Lanes {
            kind,
            size: u8::try_from(size).ok()?,
            count: u8::try_from(count).ok()?,
            elem,
        })
    }

    /// The value of `count`, a name or a member of one written in the procedure, as a count. A
    /// name or a member of a type that is bound in the procedure is read from the binding; any
    /// other expression is evaluated.
    fn lane_count(&mut self, scope: ScopeId, count: &ast::Expr) -> Option<usize> {
        let value = match &count.kind {
            ExprKind::Ident(name, _) => self.bound_constant(scope, *name),
            ExprKind::Member(base, member, _) => {
                let Some(Value::Type(ty)) =
                    name_of(base).and_then(|b| self.bound_constant(scope, b))
                else {
                    return self.evaluated_count(scope, count);
                };
                let found = self.struct_constant(ty, member.name).ok().flatten()?;

                match self.entity(*found.first()?).kind {
                    scope::EntityKind::Const {
                        ref value, ..
                    } => Some(value.clone()),
                    _ => None,
                }
            }
            _ => None,
        };

        match value {
            Some(Value::Int(n)) => usize::try_from(n).ok(),
            Some(_) => None,
            None => self.evaluated_count(scope, count),
        }
    }

    /// The constant `name` is bound to in `scope`, when it is one.
    fn bound_constant(&mut self, scope: ScopeId, name: Sym) -> Option<Value> {
        let found = self.lookup(scope, name).ok()?;

        match found.as_slice() {
            [entity] => match &self.entity(*entity).kind {
                scope::EntityKind::Const {
                    value, ..
                } => Some(value.clone()),
                _ => None,
            },
            _ => None,
        }
    }

    fn evaluated_count(&mut self, scope: ScopeId, count: &ast::Expr) -> Option<usize> {
        match self.eval_const_value(scope, count).ok()? {
            Value::Int(n) => usize::try_from(n).ok(),
            _ => None,
        }
    }

    /// The statements of `stmts` with every static `#if` replaced by the branch it takes.
    fn taken_stmts<'a>(
        &mut self,
        scope: ScopeId,
        stmts: &'a [ast::Stmt],
    ) -> Option<Vec<&'a ast::Stmt>> {
        let mut taken = Vec::with_capacity(stmts.len());

        for stmt in stmts {
            let StmtKind::StaticIf(branch) = &stmt.kind else {
                taken.push(stmt);

                continue;
            };
            let Value::Bool(holds) = self.eval_const_value(scope, &branch.cond).ok()? else {
                return None;
            };
            let arm = if holds {
                &branch.then_branch
            } else {
                &branch.else_branch
            };

            taken.extend(self.taken_stmts(scope, arm)?);
        }

        Some(taken)
    }
}

/// The lane `x.lanes[it]` of a parameter or the result `x`: `x` and the name of the member.
fn lane_of(e: &ast::Expr, it: Sym) -> Option<(Sym, Sym)> {
    let ExprKind::Index(array, index) = &e.kind else {
        return None;
    };
    let ExprKind::Member(base, member, _) = &array.kind else {
        return None;
    };

    (name_of(index)? == it).then_some((name_of(base)?, member.name))
}

fn name_of(e: &ast::Expr) -> Option<Sym> {
    match e.kind {
        ExprKind::Ident(name, _) => Some(name),
        _ => None,
    }
}

fn is_named(e: &ast::Expr, name: &str) -> bool {
    name_of(e).is_some_and(|n| n.as_str() == name)
}

fn is_int(e: &ast::Expr, value: u128) -> bool {
    matches!(&e.kind, ExprKind::Int(n, _) if n.get() == value)
}

/// Whether the type expressions `a` and `b` are written the same: names, members and calls of
/// them, such as `Vector(T, N)`.
fn same_type(a: &ast::Expr, b: &ast::Expr) -> bool {
    match (&a.kind, &b.kind) {
        (ExprKind::Ident(x, _), ExprKind::Ident(y, _)) => x == y,
        (ExprKind::Member(x, xm, _), ExprKind::Member(y, ym, _)) => {
            xm.name == ym.name && same_type(x, y)
        }
        (
            ExprKind::Call {
                callee: x,
                args: xs,
                ..
            },
            ExprKind::Call {
                callee: y,
                args: ys,
                ..
            },
        ) => {
            same_type(x, y)
                && xs.len() == ys.len()
                && xs.iter().zip(ys).all(|(x, y)| {
                    x.name.is_none() && y.name.is_none() && same_type(&x.value, &y.value)
                })
        }
        _ => false,
    }
}

/// The statement a loop body is: itself, or the only one in its block.
fn only_stmt(body: &ast::Stmt) -> Option<&ast::Stmt> {
    match &body.kind {
        StmtKind::Block(block) => match &block.stmts[..] {
            [stmt] => only_stmt(stmt),
            _ => None,
        },
        _ => Some(body),
    }
}

/// The names of the parameters that are values, in order.
fn runtime_params(header: &ast::ProcHeader) -> Option<Vec<Sym>> {
    header
        .params
        .iter()
        .filter(|p| !p.baked)
        .map(|p| p.name.map(|n| n.name))
        .collect()
}

/// A loop over what is not an iteration over a collection by pointer, in reverse or by a
/// modifier, with the names `it` and `it_index`.
fn plain(each: &ast::For) -> bool {
    each.it.is_none()
        && each.index.is_none()
        && !each.by_pointer
        && !each.reverse
        && each.pointer_if.is_none()
        && each.reverse_if.is_none()
        && each.iterator.is_none()
        && each.flags.is_empty()
}

/// The `count` of a loop `for 0..count - 1`, when `count` is a name, a member of one or a number.
fn counted_range(each: &ast::For) -> Option<&ast::Expr> {
    let ForOver::Range(first, last) = &each.over else {
        return None;
    };
    let ExprKind::Binary(BinOp::Sub, count, one) = &last.kind else {
        return None;
    };
    let simple = matches!(
        count.kind,
        ExprKind::Ident(_, _) | ExprKind::Member(..) | ExprKind::Int(..)
    );

    (plain(each) && simple && is_int(first, 0) && is_int(one, 1)).then_some(count)
}

/// The assignment a loop body is: its target, how it assigns, and the value.
fn only_assign(body: &ast::Stmt) -> Option<(&ast::Expr, AssignOp, &ast::Expr)> {
    let StmtKind::Assign {
        op,
        lhs,
        rhs,
    } = &only_stmt(body)?.kind
    else {
        return None;
    };
    let ([target], [value]) = (&lhs[..], &rhs[..]) else {
        return None;
    };

    Some((target, *op, value))
}

/// The declaration of one variable that is not a constant.
fn declared(stmt: &ast::Stmt) -> Option<(Sym, &ast::Decl)> {
    let StmtKind::Decl(decl) = &stmt.kind else {
        return None;
    };
    let [name] = &decl.names[..] else {
        return None;
    };

    (decl.kind == DeclKind::Var && !decl.using && !decl.backtick).then_some((name.name, decl))
}

/// Whether `stmt` is `return result;`.
fn returns(stmt: &ast::Stmt, result: Sym) -> bool {
    let StmtKind::Return {
        values,
        backtick: false,
        macro_constant: false,
    } = &stmt.kind
    else {
        return false;
    };

    matches!(&values[..], [v] if v.name.is_none() && name_of(&v.value) == Some(result))
}

/// What the body `stmts` of `lit` is, if it is one of the shapes of this module.
fn lane_shape<'a>(lit: &'a ast::ProcLit, stmts: &[&'a ast::Stmt]) -> Option<Shape<'a>> {
    let params = runtime_params(&lit.header)?;

    elementwise(&lit.header, &params, stmts).or_else(|| reduction(&params, stmts))
}

/// The body is exactly `result: R = ---;`, one loop over the lanes of `result` and
/// `return result;`, with `R` the type it returns.
fn elementwise<'a>(
    header: &ast::ProcHeader,
    params: &[Sym],
    stmts: &[&'a ast::Stmt],
) -> Option<Shape<'a>> {
    let [returned] = &header.returns[..] else {
        return None;
    };
    let returned = returned.ty.as_ref()?;
    let [declare, repeat, give] = stmts else {
        return None;
    };

    // result: R = ---;
    let (result, decl) = declared(declare)?;
    let uninitialized = matches!(decl.value.get().map(|v| &v.kind), Some(ExprKind::Uninit));

    if !uninitialized || !same_type(decl.ty.as_ref()?, returned) || !returns(give, result) {
        return None;
    }

    // for 0..count - 1 result.lanes[it] = value;
    let StmtKind::For(each) = &repeat.kind else {
        return None;
    };
    let count = counted_range(each)?;
    let (target, AssignOp::Assign, value) = only_assign(&each.body)? else {
        return None;
    };
    let it = Sym::intern("it");
    let (written, member) = lane_of(target, it)?;

    if written != result {
        return None;
    }

    let lane = |e: &ast::Expr| match lane_of(e, it) {
        Some((x, m)) if m == member => Some(x),
        _ => None,
    };
    let (op, vectors) = match (&value.kind, params) {
        // A scalar parameter in every lane.
        (ExprKind::Ident(x, _), [scalar]) if x == scalar => (ir::LaneOp::Splat, 0),
        (ExprKind::Binary(op, l, r), [a, b]) if lane(l) == Some(*a) && lane(r) == Some(*b) => {
            let op = match op {
                BinOp::Add => ir::LaneOp::Add,
                BinOp::Sub => ir::LaneOp::Sub,
                BinOp::Mul => ir::LaneOp::Mul,
                BinOp::BitAnd => ir::LaneOp::And,
                BinOp::BitOr => ir::LaneOp::Or,
                BinOp::BitXor => ir::LaneOp::Xor,
                _ => return None,
            };

            (op, 2)
        }
        (ExprKind::Unary(UnOp::BitNot, l), [a]) if lane(l) == Some(*a) => (ir::LaneOp::Not, 1),
        (
            ExprKind::Ifx {
                cond,
                then_value: Some(yes),
                else_value: Some(no),
                is_static: false,
            },
            [a, b],
        ) => {
            let ExprKind::Binary(compare, l, r) = &cond.kind else {
                return None;
            };

            if lane(l) != Some(*a) || lane(r) != Some(*b) {
                return None;
            }

            let op = if lane(yes) == Some(*a) && lane(no) == Some(*b) {
                // `a < b then a else b` is the lesser of the two.
                match compare {
                    BinOp::Lt => ir::LaneOp::Min,
                    BinOp::Gt => ir::LaneOp::Max,
                    _ => return None,
                }
            } else if is_mask_lane(yes, result, member) && is_int(no, 0) {
                match compare {
                    BinOp::Eq => ir::LaneOp::Eq,
                    BinOp::Ne => ir::LaneOp::Ne,
                    BinOp::Lt => ir::LaneOp::Lt,
                    BinOp::Le => ir::LaneOp::Le,
                    BinOp::Gt => ir::LaneOp::Gt,
                    BinOp::Ge => ir::LaneOp::Ge,
                    _ => return None,
                }
            } else {
                return None;
            };

            (op, 2)
        }
        _ => return None,
    };

    Some(Shape {
        op,
        vectors,
        count: Count::Lanes(count),
    })
}

/// Whether `e` is `~cast(u64) 0`: every bit of a `u64` set.
fn is_all_ones(e: &ast::Expr) -> bool {
    let ExprKind::Unary(UnOp::BitNot, cast) = &e.kind else {
        return false;
    };

    matches!(&cast.kind, ExprKind::Cast { ty: Some(ty), value, .. } if is_named(ty, "u64") && is_int(value, 0))
}

/// Whether `e` is `~cast(type_of(result.lanes[0])) 0`: every bit of a lane of the result set.
fn is_mask_lane(e: &ast::Expr, result: Sym, member: Sym) -> bool {
    let ExprKind::Unary(UnOp::BitNot, cast) = &e.kind else {
        return false;
    };
    let ExprKind::Cast {
        ty: Some(ty),
        value,
        ..
    } = &cast.kind
    else {
        return false;
    };
    let ExprKind::Call {
        callee,
        args,
        ..
    } = &ty.kind
    else {
        return false;
    };
    let [arg] = &args[..] else {
        return false;
    };
    let ExprKind::Index(array, first) = &arg.value.kind else {
        return false;
    };
    let ExprKind::Member(base, name, _) = &array.kind else {
        return false;
    };

    is_int(value, 0)
        && is_int(first, 0)
        && is_named(callee, "type_of")
        && name_of(base) == Some(result)
        && name.name == member
}

/// The body reduces the lanes of its one parameter `mask` to a `u64`:
///
/// ```jai
/// result: u64;
/// for 0..N - 1 result |= mask.lanes[it];
/// return result;
/// ```
///
/// or `result := ~cast(u64) 0;` and `&=`, or the bit per lane (`bits |= (cast(u64) (mask.lanes[it]
/// & 1)) << it`), or the same of the words of the mask, which `memcpy` copied into an array of
/// `u64` (and, for the and, `if result != ~cast(u64) 0 result = 0;`).
fn reduction<'a>(params: &[Sym], stmts: &[&'a ast::Stmt]) -> Option<Shape<'a>> {
    let [mask] = params else {
        return None;
    };
    let (first, rest) = stmts.split_first()?;
    let (result, decl) = declared(first)?;
    // Where the result starts: zero, or all ones for the and.
    let and = match (&decl.ty, decl.value.get()) {
        (Some(ty), None) if is_named(ty, "u64") => false,
        (None, Some(value)) if is_all_ones(value) => true,
        _ => return None,
    };
    let it = Sym::intern("it");
    let (looped, count) = match rest {
        [repeat, give] if returns(give, result) => (repeat, None),
        [words, copy, repeat, give] if returns(give, result) && !and => {
            (repeat, Some((words, copy)))
        }
        [words, copy, repeat, check, give]
            if returns(give, result) && and && resets(check, result) =>
        {
            (repeat, Some((words, copy)))
        }
        _ => return None,
    };
    let StmtKind::For(each) = &looped.kind else {
        return None;
    };
    let (target, AssignOp::Op(joined), value) = only_assign(&each.body)? else {
        return None;
    };

    if name_of(target) != Some(result) {
        return None;
    }

    match count {
        // Over the lanes.
        None => {
            let count = counted_range(each)?;
            let lane = |e: &ast::Expr| lane_of(e, it).is_some_and(|(x, _)| x == *mask);
            let op = match joined {
                BinOp::BitOr if !and && lane(value) => ir::LaneOp::ReduceOr,
                BinOp::BitAnd if and && lane(value) => ir::LaneOp::ReduceAnd,
                BinOp::BitOr if !and && is_lane_bit(value, *mask, it) => ir::LaneOp::ToBits,
                _ => return None,
            };

            Some(Shape {
                op,
                vectors: 1,
                count: Count::Lanes(count),
            })
        }
        // Over the words.
        Some((words, copy)) => {
            let (words, array) = declared(words)?;
            let ExprKind::ArrayType {
                size: ast::ArraySize::Fixed(length),
                elem,
            } = &array.ty.as_ref()?.kind
            else {
                return None;
            };
            let uninitialized =
                matches!(array.value.get().map(|v| &v.kind), Some(ExprKind::Uninit));
            let ast::ForOver::Collection(over) = &each.over else {
                return None;
            };
            let op = match joined {
                BinOp::BitOr if !and => ir::LaneOp::ReduceOr,
                BinOp::BitAnd if and => ir::LaneOp::ReduceAnd,
                _ => return None,
            };

            (uninitialized
                && is_named(elem, "u64")
                && plain(each)
                && name_of(over) == Some(words)
                && name_of(value) == Some(it)
                && copies(copy, words, *mask))
            .then_some(Shape {
                op,
                vectors: 1,
                count: Count::Words(length),
            })
        }
    }
}

/// Whether `e` is `(cast(u64) (mask.lanes[it] & 1)) << it`: lane `it` of the mask as bit `it`.
fn is_lane_bit(e: &ast::Expr, mask: Sym, it: Sym) -> bool {
    let ExprKind::Binary(BinOp::Shl, low, shift) = &e.kind else {
        return false;
    };
    let ExprKind::Cast {
        ty: Some(ty),
        value,
        ..
    } = &low.kind
    else {
        return false;
    };
    let ExprKind::Binary(BinOp::BitAnd, lane, one) = &value.kind else {
        return false;
    };

    is_named(ty, "u64")
        && is_int(one, 1)
        && name_of(shift) == Some(it)
        && lane_of(lane, it).is_some_and(|(x, _)| x == mask)
}

/// Whether `stmt` is `if result != ~cast(u64) 0 result = 0;`.
fn resets(stmt: &ast::Stmt, result: Sym) -> bool {
    let StmtKind::If {
        cond,
        then_branch,
        else_branch: None,
    } = &stmt.kind
    else {
        return false;
    };
    let ExprKind::Binary(BinOp::Ne, left, right) = &cond.kind else {
        return false;
    };
    let assigned = only_assign(then_branch);

    name_of(left) == Some(result)
        && is_all_ones(right)
        && matches!(assigned, Some((target, AssignOp::Assign, zero)) if name_of(target) == Some(result) && is_int(zero, 0))
}

/// Whether `stmt` is `memcpy(words.data, *mask, size_of(type_of(words)));`.
fn copies(stmt: &ast::Stmt, words: Sym, mask: Sym) -> bool {
    let StmtKind::Expr(call) = &stmt.kind else {
        return false;
    };
    let ExprKind::Call {
        callee,
        args,
        ..
    } = &call.kind
    else {
        return false;
    };
    let [to, from, size] = &args[..] else {
        return false;
    };
    let named = |a: &ast::Arg| a.name.is_none() && !a.spread && !a.context;
    let to_data = matches!(&to.value.kind, ExprKind::Member(base, data, _) if name_of(base) == Some(words) && data.name.as_str() == "data");
    let from_mask = matches!(&from.value.kind, ExprKind::Unary(UnOp::Star, base) if name_of(base) == Some(mask));

    is_named(callee, "memcpy")
        && [to, from, size].into_iter().all(named)
        && to_data
        && from_mask
        && is_size_of_type_of(&size.value, words)
}

/// Whether `e` is `size_of(type_of(words))`.
fn is_size_of_type_of(e: &ast::Expr, words: Sym) -> bool {
    call_of(e, "size_of")
        .and_then(|inner| call_of(inner, "type_of"))
        .is_some_and(|inner| name_of(inner) == Some(words))
}

/// The one argument of `e`, when it is a call of `name`.
fn call_of<'a>(e: &'a ast::Expr, name: &str) -> Option<&'a ast::Expr> {
    match &e.kind {
        ExprKind::Call {
            callee,
            args,
            ..
        } if is_named(callee, name) && args.len() == 1 && args[0].name.is_none() => {
            Some(&args[0].value)
        }
        _ => None,
    }
}
