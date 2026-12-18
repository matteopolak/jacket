//! Which procedures are quiet: nothing they run can look at `context.stack_trace`, so they need
//! no node on it. A procedure is quiet when its body touches its context only to pass it on and it
//! calls only quiet procedures (directly), itself and the ones that call it back included.
//!
//! The native passes ask for every procedure; the interpreter asks as it makes the frame of each
//! procedure it runs, while bodies are still being added to the program. A procedure whose callee
//! has no body yet is not quiet *for now*, and that answer is not kept, since the body may
//! arrive. Every other answer is kept: a body only changes by being replaced, which drops them.
use super::quiet_but_for_callees;
use crate::fxhash::HashMap;
use crate::ir::Func;

/// What is known of a procedure, worst last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Verdict {
    Quiet,
    /// Not quiet yet: a body it needs is missing. Never kept.
    Pending,
    /// Something it runs can read the trace.
    Loud,
}

/// What scanning one body found.
struct Scanned {
    /// The body scanned: where its blocks are and how many, to notice a replacement.
    body: (usize, usize),
    /// The procedures it calls directly, or `None` when the body alone makes it loud.
    calls: Option<Vec<u32>>,
}

fn body_of(func: &Func) -> (usize, usize) {
    (func.blocks.as_ptr() as usize, func.blocks.len())
}

/// Whether `funcs[id]` has a body to run (a released one has no blocks).
fn has_body(funcs: &[Option<Func>], id: u32) -> bool {
    funcs
        .get(id as usize)
        .and_then(Option::as_ref)
        .is_some_and(|f| !f.blocks.is_empty())
}

/// The quiet procedures of a program, worked out on demand and remembered.
#[derive(Default)]
pub struct QuietCache {
    scans: Vec<Option<Scanned>>,
    /// Final answers (`Quiet` or `Loud`) by procedure; `Pending` where there is none.
    kept: Vec<Verdict>,
}

/// One procedure in the walk of `QuietCache::verdict`.
struct Visit {
    id: u32,
    /// How many of its calls have been walked.
    next: usize,
    /// Its depth-first number, and the least number its calls reach.
    number: usize,
    low: usize,
    /// The worst verdict among what it is and the finished procedures it calls.
    worst: Verdict,
    /// Whether its component is still open.
    open: bool,
}

impl QuietCache {
    /// A cache holding the scan of every body, for a caller that scanned them all at once.
    pub fn from_scans(funcs: &[Option<Func>], scans: Vec<Option<Vec<u32>>>) -> Self {
        let scans = scans
            .into_iter()
            .zip(funcs)
            .map(|(calls, func)| {
                Some(Scanned {
                    body: func.as_ref().map_or((0, 0), body_of),
                    calls,
                })
            })
            .collect();

        Self {
            scans,
            kept: Vec::new(),
        }
    }

    /// Whether procedure `id` is quiet, given the bodies `funcs` has now.
    pub fn is_quiet(&mut self, funcs: &[Option<Func>], id: u32) -> bool {
        self.verdict(funcs, id) == Verdict::Quiet
    }

    /// What the body of `id` calls, scanned once (again if it was replaced). `None` when there is
    /// no body or the body alone makes the procedure loud.
    fn calls(&mut self, funcs: &[Option<Func>], id: u32) -> Option<&[u32]> {
        let func = funcs.get(id as usize)?.as_ref()?;
        let body = body_of(func);

        if self.scans.len() <= id as usize {
            self.scans.resize_with(id as usize + 1, || None);
        }

        let stale = match &self.scans[id as usize] {
            Some(scanned) => scanned.body != body,
            None => true,
        };

        if stale {
            if self.scans[id as usize].is_some() {
                // A replaced body can change what its callers reach, so no answer holds.
                self.kept.clear();
            }

            self.scans[id as usize] = Some(Scanned {
                body,
                calls: quiet_but_for_callees(func),
            });
        }

        self.scans[id as usize].as_ref()?.calls.as_deref()
    }

    fn kept(&self, id: u32) -> Verdict {
        self.kept
            .get(id as usize)
            .copied()
            .unwrap_or(Verdict::Pending)
    }

    fn keep(&mut self, id: u32, verdict: Verdict) {
        if verdict != Verdict::Pending {
            if self.kept.len() <= id as usize {
                self.kept.resize(id as usize + 1, Verdict::Pending);
            }

            self.kept[id as usize] = verdict;
        }
    }

    /// The verdict on `root`: loud when it or anything it reaches is, else pending when a body
    /// is missing, else quiet. Procedures that call each other share a verdict, so the walk finds
    /// strongly connected components (Tarjan's algorithm, with an explicit stack).
    fn verdict(&mut self, funcs: &[Option<Func>], root: u32) -> Verdict {
        let settled = self.kept(root);

        if settled != Verdict::Pending {
            return settled;
        }

        let mut visits: Vec<Visit> = Vec::new();
        let mut index: HashMap<u32, usize> = HashMap::default();
        // The walk's open procedures, in the order reached, and the path from the root.
        let mut open: Vec<usize> = Vec::new();
        let mut path: Vec<usize> = Vec::new();

        let first = self.enter(funcs, root, &mut visits, &mut index, &mut open);

        path.push(first);

        if visits[first].worst == Verdict::Loud {
            return self.loud(&visits, &path);
        }

        while let Some(&top) = path.last() {
            let callee = {
                let next = visits[top].next;

                self.calls(funcs, visits[top].id)
                    .and_then(|calls| calls.get(next).copied())
            };

            if let Some(callee) = callee {
                visits[top].next += 1;

                let seen = self.kept(callee);

                if seen == Verdict::Loud {
                    return self.loud(&visits, &path);
                } else if seen != Verdict::Pending {
                    visits[top].worst = visits[top].worst.max(seen);
                } else if let Some(&v) = index.get(&callee) {
                    if visits[v].open {
                        visits[top].low = visits[top].low.min(visits[v].number);
                    } else {
                        // Finished earlier in this walk, without a final answer.
                        visits[top].worst = visits[top].worst.max(visits[v].worst);
                    }
                } else {
                    let next = self.enter(funcs, callee, &mut visits, &mut index, &mut open);

                    path.push(next);

                    if visits[next].worst == Verdict::Loud {
                        return self.loud(&visits, &path);
                    }
                }

                continue;
            }

            path.pop();

            if visits[top].low == visits[top].number {
                // `top` heads a component: it and everything opened after it.
                let start = open.iter().rposition(|&m| m == top).unwrap_or(0);
                let component: Vec<usize> = open.drain(start..).collect();
                let verdict = component
                    .iter()
                    .map(|&m| visits[m].worst)
                    .max()
                    .unwrap_or(Verdict::Quiet);

                for &m in &component {
                    visits[m].open = false;
                    visits[m].worst = verdict;
                    self.keep(visits[m].id, verdict);
                }
            }

            if let Some(&parent) = path.last() {
                if visits[top].open {
                    let low = visits[top].low;

                    visits[parent].low = visits[parent].low.min(low);
                } else {
                    let worst = visits[top].worst;

                    visits[parent].worst = visits[parent].worst.max(worst);
                }
            }
        }

        visits[first].worst
    }

    /// Something on `path` is loud, so everything on the way to it is: no need to walk further.
    fn loud(&mut self, visits: &[Visit], path: &[usize]) -> Verdict {
        for &v in path {
            self.keep(visits[v].id, Verdict::Loud);
        }

        Verdict::Loud
    }

    /// Starts the walk of `id`: its number, and what its own body says.
    fn enter(
        &mut self,
        funcs: &[Option<Func>],
        id: u32,
        visits: &mut Vec<Visit>,
        index: &mut HashMap<u32, usize>,
        open: &mut Vec<usize>,
    ) -> usize {
        let number = visits.len();
        let worst = if !has_body(funcs, id) {
            Verdict::Pending
        } else if self.calls(funcs, id).is_none() {
            Verdict::Loud
        } else {
            Verdict::Quiet
        };

        index.insert(id, number);
        open.push(number);
        visits.push(Visit {
            id,
            next: 0,
            number,
            low: number,
            worst,
            open: true,
        });

        number
    }
}
