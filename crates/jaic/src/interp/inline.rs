//! Calls to `inline` procedures, built into the body of the procedure that makes them.
//!
//! A procedure declared `inline` has no frame of its own: its body runs as part of the
//! caller's. Native code gets that from the backend; here the callee's blocks, slots and values
//! are copied into the caller's IR before the caller is lowered to ops (`code.rs`), so the
//! lowering sees one procedure, keeps the callee's locals in registers and drops the argument
//! copies. A call that is not built in (a recursive one, a callee without a body or with
//! compiler hooks, one too big) stays a call.
//!
//! What is lost is the frame: a failure inside the callee is reported in the caller's name
//! (at the callee's source location), the stack trace has no node for it, and neither the step
//! budget nor the call depth is charged.
//! Nothing is built in while a debugger, `-profile` or `-coverage` watches the frames.
use std::sync::Arc;

use super::code::fingerprint;
use crate::fxhash::HashMap;
use crate::ir::{
    BlockId, Callee, Conv, Func, FuncId, InlineHint, Inst, Program, SlotId, Term, Ty, Val,
    inst_vals, inst_vals_mut, term_uses_mut,
};

/// The most instructions an `inline` procedure may have to be built in (after the procedures it
/// calls were built into it).
const MAX_CALLEE_INSTS: usize = 400;

/// The most instructions built into one procedure, so many calls of a big `inline` procedure
/// cannot make a body of millions.
const MAX_ADDED_INSTS: usize = 6000;

/// The identity of a body (`code::fingerprint`).
pub(super) type Print = (usize, usize, usize, usize);

/// Which calls of a procedure are built in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Reach {
    /// Those in a loop of the procedure: code that runs once is not worth the work of building
    /// the call in.
    Loops,
    /// All of them, for a procedure that has been called often.
    All,
}

/// What building in the calls of one procedure made.
pub(super) struct Inlined {
    /// The procedure with the calls built in, or `None` when none was.
    pub func: Option<Func>,
    /// Whether calls outside its loops could be built in too (`Reach::All`).
    pub more: bool,
}

/// The bodies of the `inline` procedures met so far, each with the calls built into it, kept for
/// the procedures that call them.
#[derive(Default)]
pub(super) struct Bodies {
    kept: HashMap<FuncId, Kept>,
}

struct Kept {
    /// The procedure and the ones built into it, as they were.
    from: Vec<(FuncId, Print)>,
    /// The body to build in, or `None` for one that does not qualify.
    body: Option<Arc<Func>>,
}

impl Kept {
    fn holds(&self, program: &Program) -> bool {
        self.from.iter().all(|&(id, print)| {
            program
                .funcs
                .get(id.0 as usize)
                .and_then(Option::as_ref)
                .is_some_and(|f| fingerprint(f) == print)
        })
    }
}

/// Builds the calls of `func` (procedure `id`) to `inline` procedures into it, those `reach` names.
/// `None` when no call qualifies. `hooked` says whether the interpreter answers a procedure itself.
pub(super) fn inline_calls(
    program: &Program,
    bodies: &mut Bodies,
    id: FuncId,
    func: &Func,
    reach: Reach,
    hooked: &dyn Fn(FuncId) -> bool,
) -> Inlined {
    if func.debug.is_some() {
        return Inlined {
            func: None,
            more: false,
        };
    }

    let mut inliner = Inliner {
        program,
        hooked,
        more: false,
        active: vec![id],
        added: 0,
        bodies,
        from: Vec::new(),
    };
    let func = inliner.expand(func, reach);

    Inlined {
        func,
        more: inliner.more,
    }
}

struct Inliner<'p> {
    program: &'p Program,
    bodies: &'p mut Bodies,
    hooked: &'p dyn Fn(FuncId) -> bool,
    /// Set when a call outside a loop qualified and was left (`Reach::Loops`).
    more: bool,
    /// The procedures being expanded, outermost first: a call to one of them is recursion.
    active: Vec<FuncId>,
    /// Instructions built in so far.
    added: usize,
    /// The bodies this procedure is made from so far.
    from: Vec<(FuncId, Print)>,
}

/// The location in effect at the start of each block that sets none itself, as `code::build`
/// finds it, so a call's location can be put back after the callee's.
fn entry_locs(func: &Func) -> Vec<Option<(u32, u32, u32)>> {
    let mut entry: Vec<Option<(u32, u32, u32)>> = vec![None; func.blocks.len()];

    for (bi, block) in func.blocks.iter().enumerate() {
        let mut here = entry[bi];

        for inst in &block.insts {
            if let Inst::Loc {
                file,
                line,
                col,
                ..
            } = *inst
            {
                here = Some((file, line, col));
            }
        }

        let Some(here) = here else {
            continue;
        };

        for next in block.term.successors() {
            let slot = &mut entry[next.0 as usize];

            if slot.is_none() && next.0 as usize != bi {
                *slot = Some(here);
            }
        }
    }

    entry
}

impl Inliner<'_> {
    /// The procedure `callee`, when a call of it may be built in: it is declared `inline`, and
    /// neither being built nor answered by the interpreter itself.
    fn declared(&self, callee: FuncId) -> Option<&Func> {
        let declared = self.program.funcs.get(callee.0 as usize)?.as_ref()?;

        (declared.inline == InlineHint::Always
            && !self.active.contains(&callee)
            && !(self.hooked)(callee))
        .then_some(declared)
    }

    /// The body to build in for a call of `callee` with `args` and `results`, if it can be.
    fn candidate(&mut self, callee: FuncId, args: usize, results: usize) -> Option<Arc<Func>> {
        let program = self.program;

        self.declared(callee)?;

        let declared = program.funcs.get(callee.0 as usize)?.as_ref()?;
        let body = self.body(callee, declared)?;

        (body.sig.params.len() == args && body.sig.returns.len() == results).then_some(body)
    }

    /// The expanded body of `callee` (declared as `func`), when it is one to build in.
    fn body(&mut self, callee: FuncId, func: &Func) -> Option<Arc<Func>> {
        if let Some(kept) = self.bodies.kept.get(&callee)
            && kept.holds(self.program)
        {
            self.from.extend(kept.from.iter().copied());

            return kept.body.clone();
        }

        let outer = std::mem::take(&mut self.from);
        let body = if func.blocks.is_empty()
            || func.sig.conv == Conv::C
            || func.debug.is_some()
            || size(func) > MAX_CALLEE_INSTS
            || writes_parameter(func)
        {
            None
        } else {
            self.active.push(callee);

            let expanded = self.expand(func, Reach::All);

            self.active.pop();

            let body = expanded.unwrap_or_else(|| func.clone());

            (size(&body) <= MAX_CALLEE_INSTS).then(|| Arc::new(body))
        };
        let mut from = std::mem::replace(&mut self.from, outer);

        from.insert(0, (callee, fingerprint(func)));
        self.from.extend(from.iter().copied());
        self.bodies.kept.insert(
            callee,
            Kept {
                from,
                body: body.clone(),
            },
        );

        body
    }

    /// `func` with each call that qualifies and is in `reach` built in; `None` when none is.
    fn expand(&mut self, func: &Func, reach: Reach) -> Option<Func> {
        let mut sites = Vec::new();

        for (bi, block) in func.blocks.iter().enumerate() {
            for inst in &block.insts {
                if let Inst::Call(call) = inst
                    && let Callee::Func(callee) = call.callee
                    && self.declared(callee).is_some()
                {
                    sites.push(bi);
                }
            }
        }

        if sites.is_empty() {
            return None;
        }

        let looping = (reach == Reach::Loops).then(|| in_loops(func));
        let reached = |block: usize| looping.as_ref().is_none_or(|l| l[block]);

        self.more |= sites.iter().any(|&b| !reached(b));

        if !sites.iter().any(|&b| reached(b)) {
            return None;
        }

        let locs = entry_locs(func);
        let mut work = func.clone();
        let mut defs = vec![0u32; work.vals.len()];
        let mut changed = false;

        for d in defs.iter_mut().take(work.sig.params.len()) {
            *d += 1;
        }

        for block in &work.blocks {
            for inst in &block.insts {
                inst_vals(inst, &mut |v| defs[v.0 as usize] += 1, &mut |_| {});
            }
        }

        for start in (0..func.blocks.len()).filter(|&b| reached(b)) {
            let mut cur = start;

            'block: loop {
                let mut loc = if cur == start {
                    locs[start]
                } else {
                    None
                };

                for k in 0..work.blocks[cur].insts.len() {
                    if let Inst::Loc {
                        file,
                        line,
                        col,
                        ..
                    } = work.blocks[cur].insts[k]
                    {
                        loc = Some((file, line, col));
                    }

                    let Inst::Call(call) = &work.blocks[cur].insts[k] else {
                        continue;
                    };
                    let Callee::Func(callee) = call.callee else {
                        continue;
                    };
                    let (args, results) = (call.args.clone(), call.results.clone());

                    if self.added >= MAX_ADDED_INSTS {
                        break 'block;
                    }

                    let Some(body) = self.candidate(callee, args.len(), results.len()) else {
                        continue;
                    };
                    let size = size(&body);

                    if self.added + size > MAX_ADDED_INSTS {
                        continue;
                    }

                    self.added += size;
                    changed = true;
                    cur = splice(&mut work, &defs, cur, k, &args, &results, &body, loc);

                    // On with the instructions after the call.
                    continue 'block;
                }

                break;
            }
        }

        changed.then_some(work)
    }
}

/// Which blocks of `func` are in a loop: in a cycle of the control flow.
fn in_loops(func: &Func) -> Vec<bool> {
    let n = func.blocks.len();
    let successors: Vec<Vec<usize>> = func
        .blocks
        .iter()
        .map(|b| {
            let mut next = Vec::new();

            b.term.for_each_successor(|s| next.push(s.0 as usize));

            next
        })
        .collect();
    // Tarjan's strongly connected components, one block at a time with an explicit stack.
    let (mut number, mut low) = (vec![usize::MAX; n], vec![0usize; n]);
    let (mut open, mut on) = (Vec::new(), vec![false; n]);
    let mut looping = vec![false; n];
    let mut counter = 0;

    for root in 0..n {
        if number[root] != usize::MAX {
            continue;
        }

        let mut path = vec![(root, 0usize)];

        number[root] = counter;
        low[root] = counter;
        counter += 1;
        open.push(root);
        on[root] = true;

        while let Some(&(b, i)) = path.last() {
            if let Some(&next) = successors[b].get(i) {
                path.last_mut().unwrap().1 += 1;

                if number[next] == usize::MAX {
                    number[next] = counter;
                    low[next] = counter;
                    counter += 1;
                    open.push(next);
                    on[next] = true;
                    path.push((next, 0));
                } else if on[next] {
                    low[b] = low[b].min(number[next]);
                }

                continue;
            }

            path.pop();

            if low[b] == number[b] {
                let start = open.iter().rposition(|&m| m == b).unwrap_or(0);
                let component: Vec<usize> = open.drain(start..).collect();
                let cycle = component.len() > 1 || successors[b].contains(&b);

                for &m in &component {
                    on[m] = false;
                    looping[m] = cycle;
                }
            }

            if let Some(&(parent, _)) = path.last() {
                low[parent] = low[parent].min(low[b]);
            }
        }
    }

    looping
}

/// The instructions of `func`.
fn size(func: &Func) -> usize {
    func.blocks.iter().map(|b| b.insts.len()).sum()
}

/// Whether `func` assigns one of its parameters, which a built-in copy reads from the caller's
/// own values.
fn writes_parameter(func: &Func) -> bool {
    let params = func.sig.params.len() as u32;
    let mut written = false;

    for block in &func.blocks {
        for inst in &block.insts {
            inst_vals(inst, &mut |v| written |= v.0 < params, &mut |_| {});
        }
    }

    written
}

/// Replaces the call at instruction `k` of block `cur` of `work` with `body`: the instructions
/// before it end by jumping into a copy of the body, whose returns jump to a new block holding
/// the rest. Returns that block. `loc` is the source location in effect at the call.
#[expect(
    clippy::too_many_arguments,
    reason = "the call's operands and the state they are spliced into travel together"
)]
fn splice(
    work: &mut Func,
    defs: &[u32],
    cur: usize,
    k: usize,
    args: &[Val],
    results: &[Val],
    body: &Func,
    loc: Option<(u32, u32, u32)>,
) -> usize {
    let params = body.sig.params.len();
    let val_base = work.vals.len() as u32;
    let slot_base = work.slots.len() as u32;
    let block_base = work.blocks.len() as u32;
    let rest = block_base + body.blocks.len() as u32;

    work.vals.extend(body.vals.iter().copied());
    work.slots.extend(body.slots.iter().copied());

    let mut map: Vec<Val> = (0..body.vals.len() as u32)
        .map(|v| {
            if (v as usize) < params {
                args[v as usize]
            } else {
                Val(val_base + v)
            }
        })
        .collect();

    // A value the body defines once, returned from its only exit, is defined as the call's
    // result directly, so no copy is needed.
    let returns: Vec<&Vec<Val>> = body
        .blocks
        .iter()
        .filter_map(|b| match &b.term {
            Term::Ret(values) => Some(values),
            _ => None,
        })
        .collect();
    let mut body_defs = vec![0u32; body.vals.len()];

    for block in &body.blocks {
        for inst in &block.insts {
            inst_vals(inst, &mut |v| body_defs[v.0 as usize] += 1, &mut |_| {});
        }
    }

    let mut direct = vec![false; results.len()];

    if let [values] = returns.as_slice() {
        for (i, (&r, &result)) in values.iter().zip(results).enumerate() {
            let fresh = values[..i].iter().all(|&other| other != r);

            if fresh
                && r.0 as usize >= params
                && body_defs[r.0 as usize] == 1
                && defs.get(result.0 as usize).copied() == Some(1)
                && !args.contains(&result)
                && work.vals[result.0 as usize] == body.vals[r.0 as usize]
            {
                map[r.0 as usize] = result;
                direct[i] = true;
            }
        }
    }

    let zero = Val(work.vals.len() as u32);
    let mut needs_zero = false;

    for block in &body.blocks {
        let mut copy = block.clone();

        for inst in &mut copy.insts {
            inst_vals_mut(inst, &mut |v| *v = map[v.0 as usize]);

            if let Inst::SlotAddr {
                slot, ..
            } = inst
            {
                *slot = SlotId(slot.0 + slot_base);
            }

            if let Inst::Loc {
                scope, ..
            } = inst
            {
                *scope = 0;
            }
        }

        match &mut copy.term {
            Term::Ret(values) => {
                for (i, &v) in values.iter().enumerate() {
                    if !direct[i] {
                        needs_zero = true;
                        copy.insts.push(Inst::PtrAdd {
                            dst: results[i],
                            base: map[v.0 as usize],
                            offset: zero,
                            inbounds: false,
                        });
                    }
                }

                copy.term = Term::Jump(BlockId(rest));
            }
            other => {
                term_uses_mut(other, &mut |v| *v = map[v.0 as usize]);
                retarget(other, block_base);
            }
        }

        work.blocks.push(copy);
    }

    // The block after the call.
    let tail: Vec<Inst> = work.blocks[cur].insts.drain(k + 1..).collect();
    let mut after = work.blocks[cur].clone();

    after.insts = tail;
    after.insts.splice(
        0..0,
        loc.map(|(file, line, col)| Inst::Loc {
            line,
            col,
            file,
            scope: 0,
        }),
    );
    work.blocks.push(after);

    // The call becomes the jump into the body, after the constant the copies of results need.
    work.blocks[cur].insts.pop();
    work.blocks[cur].term = Term::Jump(BlockId(block_base));

    if needs_zero {
        work.vals.push(Ty::I64);
        work.blocks[cur].insts.push(Inst::IConst {
            dst: zero,
            ty: Ty::I64,
            value: 0,
        });
    }

    rest as usize
}

/// Renumbers the blocks a terminator goes to.
fn retarget(term: &mut Term, by: u32) {
    match term {
        Term::Jump(b) => b.0 += by,
        Term::Branch {
            then_block,
            else_block,
            ..
        } => {
            then_block.0 += by;
            else_block.0 += by;
        }
        Term::Switch {
            cases,
            default,
            ..
        } => {
            for case in cases {
                case.1.0 += by;
            }

            default.0 += by;
        }
        Term::Ret(_) | Term::Unreachable => {}
    }
}
