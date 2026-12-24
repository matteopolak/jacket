//! Registers shared by values that are never needed at the same time.
//!
//! The IR gives every value a number of its own, and a large procedure has hundreds. With a
//! register for each, a few nested calls of such a procedure (`print` of nested values) fill the
//! interpreter's stack. Here every register of the code gets a life, the ops from the first to
//! the last that may need what it holds, and registers whose lives do not meet become one.
//!
//! A life is a single run of ops, in the order the ops are in. A value written once, before
//! everything that reads it, is alive from there to its last read; when a loop starts in between,
//! to the end of that loop, which can come round to a read again. For any other register (a local,
//! which can hold a value from one round of a loop to the next) every loop its life touches is
//! part of it. So it is for all of them in the rare code with a loop that nothing before it leads
//! to: there, what is written before a read may stand after it.
//!
//! An op the IR still runs (`Op::Ir`, `Op::Term`) names values by their number: `Code::value_regs`
//! says which register each has.
use std::cmp::Reverse;
use std::collections::BinaryHeap;

use super::promote::{Use, ir_regs, visit};
use super::{CodeBlock, Op};
use crate::ir::{self, FuncOrigin, Term};

/// Code with fewer registers than this is left as it is: there is little to gain.
const FEW: usize = 128;

/// When a register is needed, in times (`read_time`).
#[derive(Clone, Copy)]
struct Life {
    from: u32,
    to: u32,
    /// Ops of the code that write the register.
    writes: u32,
    /// Whether the first thing to touch the register writes it.
    written_first: bool,
}

const UNUSED: Life = Life {
    from: u32::MAX,
    to: 0,
    writes: 0,
    written_first: false,
};

/// Times are two to an op, one for what it reads and one for what it writes, after the entry's.
fn read_time(op: usize) -> u32 {
    2 * op as u32 + 1
}

fn write_time(op: usize) -> u32 {
    2 * op as u32 + 2
}

/// Whether `op` is done with what it reads before it writes: its result may then replace one of
/// its operands.
fn reads_before_writing(op: &Op) -> bool {
    !matches!(
        op,
        Op::Ir { .. } | Op::Call { .. } | Op::CallPointer { .. } | Op::WideInt { .. }
    )
}

/// Renumbers the registers of `ops`, whose jumps name ops, so that few are needed. `defs` is how
/// often the IR writes each of its values, the entry included. Returns how many there are now,
/// and the register of each IR value when an op needs to know.
pub(super) fn share(
    func: &ir::Func,
    defs: &[u32],
    ops: &mut [Op],
    pool: &mut [u32],
    blocks: &[CodeBlock],
    nregs: usize,
) -> (usize, Vec<u32>) {
    // The compiler calls the wrapper of a `#run` once and nothing it reaches calls it again, so
    // there is never more than one frame of it to make small.
    if nregs < FEW || func.origin != FuncOrigin::Procedure {
        return (nregs, Vec::new());
    }

    let params = func.sig.params.len();
    let mut lives = lives(func, ops, pool, nregs);
    let (loops, in_order) = loops(func, ops, blocks);
    let joined = join(&loops);

    for (reg, life) in lives.iter_mut().enumerate() {
        if life.from == u32::MAX {
            continue;
        }

        // The entry writes a parameter.
        let once = in_order
            && defs.get(reg).is_some_and(|&n| n <= 1)
            && life.written_first
            && life.writes <= u32::from(reg >= params);

        extend(life, once, &loops, &joined);
    }

    let new = assign(&lives, params, 2 * ops.len() + 1);
    let mut named = false;

    for op in &mut *ops {
        named |= matches!(op, Op::Ir { .. } | Op::Term { .. });
        visit(op, pool, &mut |_, reg| *reg = new[*reg as usize]);
    }

    let count = new
        .iter()
        .zip(&lives)
        .filter(|(_, life)| life.from != u32::MAX)
        .map(|(&reg, _)| reg as usize + 1)
        .max()
        .unwrap_or(0);
    let mut value_regs = if named {
        new
    } else {
        Vec::new()
    };

    value_regs.truncate(func.vals.len());
    (count.max(params), value_regs)
}

/// The ops from the first to the last that touch each register.
fn lives(func: &ir::Func, ops: &mut [Op], pool: &mut [u32], nregs: usize) -> Vec<Life> {
    let mut lives = vec![UNUSED; nregs];

    // The entry writes the parameters, all at once.
    for life in lives.iter_mut().take(func.sig.params.len()) {
        life.from = 0;
        life.written_first = true;
    }

    let (mut reads, mut writes) = (Vec::new(), Vec::new());

    for (i, op) in ops.iter_mut().enumerate() {
        let read_until = if reads_before_writing(op) {
            read_time(i)
        } else {
            write_time(i)
        };
        let mut touch = |usage: Use, reg: u32| {
            let life = &mut lives[reg as usize];

            match usage {
                Use::Read => {
                    life.from = life.from.min(read_time(i));
                    life.to = life.to.max(read_until);
                }
                Use::Write => {
                    life.written_first |= life.from == u32::MAX;
                    life.from = life.from.min(write_time(i));
                    life.to = life.to.max(write_time(i));
                    life.writes += 1;
                }
            }
        };

        visit(op, pool, &mut |usage, reg| touch(usage, *reg));

        if matches!(op, Op::Ir { .. } | Op::Term { .. }) {
            reads.clear();
            writes.clear();
            ir_regs(func, op, &mut reads, &mut writes);

            for &reg in &reads {
                touch(Use::Read, reg);
            }

            for &reg in &writes {
                touch(Use::Write, reg);
            }
        }
    }

    lives
}

/// The runs of ops that a jump backwards can repeat, as times, in the order of their starts, and
/// whether each start is also reached by going only forwards.
fn loops(func: &ir::Func, ops: &[Op], blocks: &[CodeBlock]) -> (Vec<(u32, u32)>, bool) {
    let mut loops = Vec::new();
    let mut in_order = true;
    // Which ops are reached by going only forwards, as far as is known at each.
    let mut reached = vec![false; ops.len() + 1];

    reached[0] = true;

    for (i, op) in ops.iter().enumerate() {
        let here = reached[i];
        let mut jump = |from: usize, target: u32| {
            if target as usize <= from {
                loops.push((read_time(target as usize), write_time(from)));
                in_order &= reached[target as usize];
            } else {
                reached[target as usize] |= here;
            }
        };

        match *op {
            Op::Jump {
                target,
            }
            | Op::Branch {
                target, ..
            }
            | Op::BranchCmp {
                target, ..
            }
            | Op::BranchCmpImm {
                target, ..
            }
            | Op::BranchTest {
                target, ..
            } => jump(i, target),
            Op::Term {
                block,
            } => {
                if let Term::Switch {
                    cases,
                    default,
                    ..
                } = &func.blocks[block as usize].term
                {
                    for to in cases.iter().map(|(_, to)| to).chain([default]) {
                        jump(i, blocks[to.0 as usize].start);
                    }
                }
            }
            _ => {}
        }

        reached[i + 1] |= here
            && !matches!(
                op,
                Op::Jump { .. } | Op::Term { .. } | Op::Ret0 | Op::Ret1 { .. } | Op::RetN { .. }
            );
    }

    loops.sort_unstable();
    // Of the loops with one start, the longest.
    loops.dedup_by(|next, kept| {
        let same = next.0 == kept.0;

        if same {
            kept.1 = kept.1.max(next.1);
        }

        same
    });
    (loops, in_order)
}

/// Makes `life` hold the loops that can come round to it: those that start in it when the value
/// is written `once`, before every read, and otherwise all it touches (`joined`).
fn extend(life: &mut Life, once: bool, loops: &[(u32, u32)], joined: &[(u32, u32)]) {
    if once {
        let first = loops.partition_point(|&(start, _)| start <= life.from);

        for &(start, end) in &loops[first..] {
            if start > life.to {
                break;
            }

            life.to = life.to.max(end);
        }

        return;
    }

    if let Some(&(start, _)) = at(joined, life.from) {
        life.from = start;
    }

    if let Some(&(_, end)) = at(joined, life.to) {
        life.to = end;
    }
}

/// The run of `joined`, which do not meet, that holds `time`.
fn at(joined: &[(u32, u32)], time: u32) -> Option<&(u32, u32)> {
    let after = joined.partition_point(|&(start, _)| start <= time);

    joined[..after].last().filter(|&&(_, end)| end >= time)
}

/// `loops` with those that overlap made one: what touches one of them is in all of it.
fn join(loops: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut joined = loops.to_vec();

    joined.dedup_by(|next, kept| {
        let meets = next.0 <= kept.1;

        if meets {
            kept.1 = kept.1.max(next.1);
        }

        meets
    });
    joined
}

/// The new register of each: a parameter keeps its own, where the entry puts it, and any other
/// takes the lowest that is free for all its life. `times`: how many there are.
fn assign(lives: &[Life], params: usize, times: usize) -> Vec<u32> {
    const NONE: u32 = u32::MAX;

    let mut new: Vec<u32> = (0..lives.len() as u32).collect();
    // The registers by the time they are first needed: the first of each time, and after each
    // register the next of the same time.
    let mut first = vec![NONE; times];
    let mut next = vec![NONE; lives.len()];

    for reg in (params..lives.len()).rev() {
        if lives[reg].from != u32::MAX {
            next[reg] = std::mem::replace(&mut first[lives[reg].from as usize], reg as u32);
        }
    }

    let mut taken: BinaryHeap<Reverse<(u32, u32)>> = (0..params)
        .map(|reg| Reverse((lives[reg].to, reg as u32)))
        .collect();
    let mut free: BinaryHeap<Reverse<u32>> = BinaryHeap::new();
    let mut count = params as u32;

    for (from, first) in first.into_iter().enumerate() {
        let mut at = first;

        if at == NONE {
            continue;
        }

        while let Some(&Reverse((to, held))) = taken.peek()
            && to < from as u32
        {
            taken.pop();
            free.push(Reverse(held));
        }

        while at != NONE {
            let reg = at as usize;
            let to = free.pop().map_or_else(
                || {
                    count += 1;
                    count - 1
                },
                |Reverse(reg)| reg,
            );

            new[reg] = to;
            taken.push(Reverse((lives[reg].to, to)));
            at = next[reg];
        }
    }

    new
}
