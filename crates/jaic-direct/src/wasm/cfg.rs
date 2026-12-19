//! Structured control flow from a function's block graph, by the dominator-tree method
//! (Ramsey, "Beyond Relooper", 2022).
//!
//! Blocks are numbered in reverse post-order and the dominator tree is built. A block with two
//! or more forward edges into it (a *merge* block) is placed right after a wasm `block` that
//! encloses the code of its immediate dominator, so a forward branch to it is a `br` out of that
//! `block`. A block that is the target of a back edge (a loop header) is wrapped in a `loop`, so
//! a back edge is a `br` to that `loop`. Any other block has exactly one way in and is written
//! where that edge is taken. The graph must be reducible (every back edge goes to a block that
//! dominates its source); Jai has no `goto`, so the IR always is, and anything else is an
//! [`Irreducible`] error.
//!
//! The walk keeps an explicit work list rather than recursing, so a chain of thousands of blocks
//! needs no deep native stack.

/// How a block ends, as the structuring sees it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Exit {
    Jump(u32),
    /// `then`, `else`.
    Branch(u32, u32),
    /// The targets of the cases, then the default.
    Switch(Vec<u32>),
    Return,
    Unreachable,
}

impl Exit {
    /// Calls `f` with each block this exit goes to, an edge each.
    pub fn for_each(&self, mut f: impl FnMut(u32)) {
        match self {
            Exit::Jump(t) => f(*t),
            Exit::Branch(a, b) => {
                f(*a);
                f(*b);
            }
            Exit::Switch(targets) => targets.iter().for_each(|&t| f(t)),
            Exit::Return | Exit::Unreachable => {}
        }
    }
}

/// One step of the structured code.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ctl {
    /// `block` (no result).
    Block,
    /// `loop`.
    Loop,
    End,
    /// The instructions of the block.
    Body(u32),
    /// The block's `Branch`: its condition, then `if`; the then-arm follows, then [`Ctl::Else`],
    /// the else-arm and [`Ctl::End`].
    If(u32),
    Else,
    /// `br` to the construct this many levels out.
    Br(u32),
    /// The block's `Switch`: the depth of each target, in [`Exit::Switch`] order.
    Switch(u32, Vec<u32>),
    /// The block's `Ret`.
    Return(u32),
    /// The block's `Unreachable`.
    Unreachable(u32),
}

/// A back edge to a block that does not dominate its source.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Irreducible {
    pub from: u32,
    pub to: u32,
}

impl std::fmt::Display for Irreducible {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the control flow is irreducible: block {} jumps back to block {}, which does not dominate it",
            self.from, self.to
        )
    }
}

const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
enum Frame {
    Follow(u32),
    LoopHead(u32),
    Plain,
}

enum Task {
    Tree(u32),
    Within(u32, usize),
    Emit(Ctl),
    Push(Frame),
    Pop,
    Term(u32),
    Branch(u32, u32),
    SwitchOut(u32, Vec<u32>),
}

/// Reusable memory for [`structure`].
#[derive(Default)]
pub struct Scratch {
    rpo: Vec<u32>,
    order: Vec<u32>,
    idom: Vec<u32>,
    preds: Vec<Vec<u32>>,
    forward_in: Vec<u32>,
    loop_header: Vec<bool>,
    merges: Vec<Vec<u32>>,
    follow_pos: Vec<u32>,
    loop_pos: Vec<u32>,
}

impl Scratch {
    /// Whether block `b` is reachable from the entry, after [`structure`] ran.
    pub fn reachable(&self, b: u32) -> bool {
        self.rpo.get(b as usize).is_some_and(|&n| n != NONE)
    }
}

fn reverse_post_order(exits: &[Exit], s: &mut Scratch) {
    let n = exits.len();

    s.rpo.clear();
    s.rpo.resize(n, NONE);
    s.order.clear();

    if n == 0 {
        return;
    }

    // Iterative depth-first search: (block, next successor to look at).
    let mut seen = vec![false; n];
    let mut stack: Vec<(u32, usize)> = vec![(0, 0)];
    let mut post = Vec::with_capacity(n);

    seen[0] = true;

    while let Some(&mut (b, ref mut i)) = stack.last_mut() {
        let mut succs = Vec::new();

        exits[b as usize].for_each(|t| succs.push(t));

        if let Some(&t) = succs.get(*i) {
            *i += 1;

            if !seen[t as usize] {
                seen[t as usize] = true;
                stack.push((t, 0));
            }
        } else {
            post.push(b);
            stack.pop();
        }
    }

    for (i, &b) in post.iter().rev().enumerate() {
        s.rpo[b as usize] = i as u32;
        s.order.push(b);
    }
}

fn dominators(exits: &[Exit], s: &mut Scratch) {
    let n = exits.len();

    s.preds.iter_mut().for_each(Vec::clear);
    s.preds.resize_with(n, Vec::new);

    for &b in &s.order {
        exits[b as usize].for_each(|t| s.preds[t as usize].push(b));
    }

    s.idom.clear();
    s.idom.resize(n, NONE);

    if n == 0 {
        return;
    }

    s.idom[0] = 0;

    let rpo = &s.rpo;
    let intersect = |idom: &[u32], mut a: u32, mut b: u32| {
        while a != b {
            while rpo[a as usize] > rpo[b as usize] {
                a = idom[a as usize];
            }

            while rpo[b as usize] > rpo[a as usize] {
                b = idom[b as usize];
            }
        }

        a
    };
    let mut changed = true;

    while changed {
        changed = false;

        for &b in s.order.iter().skip(1) {
            let mut new = NONE;

            for &p in &s.preds[b as usize] {
                if s.idom[p as usize] == NONE {
                    continue;
                }

                new = if new == NONE {
                    p
                } else {
                    intersect(&s.idom, p, new)
                };
            }

            if s.idom[b as usize] != new {
                s.idom[b as usize] = new;
                changed = true;
            }
        }
    }
}

fn dominates(idom: &[u32], a: u32, mut b: u32) -> bool {
    loop {
        if a == b {
            return true;
        }

        if b == 0 {
            return false;
        }

        b = idom[b as usize];
    }
}

/// Writes the structured code of the graph `exits` (block 0 is the entry) to `out`. Blocks
/// not reachable from the entry are left out.
///
/// # Errors
/// [`Irreducible`] naming a back edge whose target does not dominate its source.
pub fn structure(exits: &[Exit], s: &mut Scratch, out: &mut Vec<Ctl>) -> Result<(), Irreducible> {
    let n = exits.len();

    out.clear();
    reverse_post_order(exits, s);
    dominators(exits, s);

    s.forward_in.clear();
    s.forward_in.resize(n, 0);
    s.loop_header.clear();
    s.loop_header.resize(n, false);

    for &u in &s.order {
        let mut bad = None;

        exits[u as usize].for_each(|v| {
            if s.rpo[v as usize] > s.rpo[u as usize] {
                s.forward_in[v as usize] += 1;
            } else {
                s.loop_header[v as usize] = true;

                if !dominates(&s.idom, v, u) {
                    bad = Some(Irreducible {
                        from: u,
                        to: v,
                    });
                }
            }
        });

        if let Some(e) = bad {
            return Err(e);
        }
    }

    s.merges.iter_mut().for_each(Vec::clear);
    s.merges.resize_with(n, Vec::new);

    for &b in s.order.iter().skip(1) {
        if s.forward_in[b as usize] >= 2 {
            s.merges[s.idom[b as usize] as usize].push(b);
        }
    }

    for m in &mut s.merges {
        // The latest block is the outermost: its code comes last.
        m.sort_by_key(|&b| std::cmp::Reverse(s.rpo[b as usize]));
    }

    s.follow_pos.clear();
    s.follow_pos.resize(n, NONE);
    s.loop_pos.clear();
    s.loop_pos.resize(n, NONE);

    if n == 0 {
        return Ok(());
    }

    let mut ctx: Vec<Frame> = Vec::new();
    let mut work = vec![Task::Tree(0)];
    let depth = |ctx: &[Frame], pos: u32| {
        debug_assert_ne!(pos, NONE, "a branch target is in scope");
        ctx.len() as u32 - 1 - pos
    };

    while let Some(task) = work.pop() {
        match task {
            Task::Tree(x) => {
                if s.loop_header[x as usize] {
                    work.push(Task::Emit(Ctl::End));
                    work.push(Task::Pop);
                    work.push(Task::Within(x, 0));
                    work.push(Task::Push(Frame::LoopHead(x)));
                    work.push(Task::Emit(Ctl::Loop));
                } else {
                    work.push(Task::Within(x, 0));
                }
            }
            Task::Within(x, i) => {
                if let Some(&y) = s.merges[x as usize].get(i) {
                    work.push(Task::Tree(y));
                    work.push(Task::Emit(Ctl::End));
                    work.push(Task::Pop);
                    work.push(Task::Within(x, i + 1));
                    work.push(Task::Push(Frame::Follow(y)));
                    work.push(Task::Emit(Ctl::Block));
                } else {
                    work.push(Task::Term(x));
                    work.push(Task::Emit(Ctl::Body(x)));
                }
            }
            Task::Emit(c) => out.push(c),
            Task::Push(f) => {
                let at = ctx.len() as u32;

                match f {
                    Frame::Follow(y) => s.follow_pos[y as usize] = at,
                    Frame::LoopHead(y) => s.loop_pos[y as usize] = at,
                    Frame::Plain => {}
                }

                ctx.push(f);
            }
            Task::Pop => match ctx.pop() {
                Some(Frame::Follow(y)) => s.follow_pos[y as usize] = NONE,
                Some(Frame::LoopHead(y)) => s.loop_pos[y as usize] = NONE,
                _ => {}
            },
            Task::Term(x) => match &exits[x as usize] {
                Exit::Jump(t) => work.push(Task::Branch(x, *t)),
                Exit::Branch(a, b) => {
                    work.push(Task::Emit(Ctl::End));
                    work.push(Task::Pop);
                    work.push(Task::Branch(x, *b));
                    work.push(Task::Emit(Ctl::Else));
                    work.push(Task::Branch(x, *a));
                    work.push(Task::Push(Frame::Plain));
                    work.push(Task::Emit(Ctl::If(x)));
                }
                Exit::Switch(targets) => {
                    // Targets written in place each get a `block` the table branches out of.
                    let inline: Vec<u32> = targets
                        .iter()
                        .copied()
                        .filter(|&t| {
                            s.rpo[t as usize] > s.rpo[x as usize] && s.forward_in[t as usize] < 2
                        })
                        .collect();

                    for &t in inline.iter().rev() {
                        work.push(Task::Tree(t));
                        work.push(Task::Emit(Ctl::End));
                        work.push(Task::Pop);
                    }

                    work.push(Task::SwitchOut(x, inline.clone()));

                    for _ in &inline {
                        work.push(Task::Push(Frame::Plain));
                        work.push(Task::Emit(Ctl::Block));
                    }
                }
                Exit::Return => out.push(Ctl::Return(x)),
                Exit::Unreachable => out.push(Ctl::Unreachable(x)),
            },
            Task::Branch(x, t) => {
                if s.rpo[t as usize] <= s.rpo[x as usize] {
                    out.push(Ctl::Br(depth(&ctx, s.loop_pos[t as usize])));
                } else if s.forward_in[t as usize] >= 2 {
                    out.push(Ctl::Br(depth(&ctx, s.follow_pos[t as usize])));
                } else {
                    work.push(Task::Tree(t));
                }
            }
            Task::SwitchOut(x, inline) => {
                let Exit::Switch(targets) = &exits[x as usize] else {
                    unreachable!("only a switch is written this way");
                };
                let depths = targets
                    .iter()
                    .map(|&t| {
                        if let Some(j) = inline.iter().position(|&i| i == t) {
                            j as u32
                        } else if s.rpo[t as usize] <= s.rpo[x as usize] {
                            depth(&ctx, s.loop_pos[t as usize])
                        } else {
                            depth(&ctx, s.follow_pos[t as usize])
                        }
                    })
                    .collect();

                out.push(Ctl::Switch(x, depths));
            }
        }
    }

    Ok(())
}
