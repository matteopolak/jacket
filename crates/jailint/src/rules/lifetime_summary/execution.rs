//! Separate code reached only by compiler runs from code reachable by the runtime.
//! Procedure values and global relocations participate, so freezing a callback does
//! not make its later runtime calls inherit compile-time storage semantics.
use jaic::ide::CompileTimeReach;
use jaic::ir::{self, Callee, FuncId, GlobalId, Inst};
use jaic::sema::procs::ProcTarget;

use super::{Compiler, HashSet, ProcId};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
    Function(FuncId),
    Global(GlobalId),
}

fn reachable(program: &ir::Program, roots: impl IntoIterator<Item = Node>) -> HashSet<Node> {
    let mut seen = HashSet::default();
    let mut pending: Vec<_> = roots.into_iter().collect();

    while let Some(node) = pending.pop() {
        if !seen.insert(node) {
            continue;
        }

        match node {
            Node::Function(id) => {
                let Some(function) = program.funcs.get(id.0 as usize).and_then(Option::as_ref)
                else {
                    continue;
                };

                for inst in function.blocks.iter().flat_map(|b| &b.insts) {
                    match inst {
                        Inst::Call(call) => {
                            if let Callee::Func(id) = call.callee {
                                pending.push(Node::Function(id));
                            }
                        }
                        Inst::FuncAddr {
                            func, ..
                        } => pending.push(Node::Function(*func)),
                        Inst::GlobalAddr {
                            global, ..
                        } => pending.push(Node::Global(*global)),
                        _ => {}
                    }
                }
            }
            Node::Global(id) => {
                for reloc in &program.globals[id.0 as usize].relocs {
                    match reloc.target {
                        ir::RelocTarget::Func(id) => pending.push(Node::Function(id)),
                        ir::RelocTarget::Global(id) => pending.push(Node::Global(id)),
                        ir::RelocTarget::Foreign(_) => {}
                    }
                }
            }
        }
    }

    seen
}

/// Keeps what the lowered bodies say about compile-time code in the compiler's facts, for a
/// compile that releases them before it is linted.
pub(crate) fn retain(compiler: &mut Compiler) {
    let kept = reach(compiler, None);

    if let Some(facts) = compiler.ed.facts_mut() {
        facts.lifetime_reach = Some(kept);
    }
}

/// The procedures only compile-time code reaches, and the callee each single-block run ends
/// with, from the lowered bodies.
fn reach(compiler: &Compiler, entry_module: Option<jaic::sema::ModuleId>) -> CompileTimeReach {
    let program = &compiler.out.program;
    let host = reachable(
        program,
        program.funcs.iter().enumerate().filter_map(|(i, f)| {
            f.as_ref()
                .filter(|f| f.origin != ir::FuncOrigin::Procedure)
                .map(|_| Node::Function(FuncId(i as u32)))
        }),
    );
    let mut roots: Vec<_> = program
        .funcs
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            let id = FuncId(i as u32);

            f.as_ref()
                .filter(|f| {
                    f.origin == ir::FuncOrigin::Procedure
                        && (!host.contains(&Node::Function(id))
                            || matches!(f.linkage, ir::Linkage::Export(_)))
                })
                .map(|_| Node::Function(id))
        })
        .collect();

    // The entry point runs at runtime even when a `#run` also calls it.
    roots.extend(compiler.pr.iter().filter_map(|(_, proc)| {
        super::is_entry_point(compiler, proc, entry_module)
            .then_some(proc.target)
            .flatten()
            .and_then(|target| match target {
                ProcTarget::Func(id) => Some(Node::Function(id)),
                ProcTarget::Foreign(_) => None,
            })
    }));
    roots.extend(
        program
            .globals
            .iter()
            .enumerate()
            .filter_map(|(i, g)| g.export.as_ref().map(|_| Node::Global(GlobalId(i as u32)))),
    );
    let runtime = reachable(program, roots);
    let only: HashSet<_> = compiler
        .pr
        .iter()
        .filter_map(|(id, proc)| {
            let Some(ProcTarget::Func(func)) = proc.target else {
                return None;
            };

            (host.contains(&Node::Function(func)) && !runtime.contains(&Node::Function(func)))
                .then_some(id)
        })
        .collect();
    let roots: HashSet<_> = program
        .funcs
        .iter()
        .filter_map(Option::as_ref)
        .filter(|f| f.origin != ir::FuncOrigin::Procedure)
        .filter(|f| f.blocks.len() == 1)
        .filter_map(|f| {
            // Argument expressions can call procedures before the outer call.
            // Only the final activation can be frozen before another call reuses
            // its stack. Branching thunks need a separate path proof.
            f.blocks[0]
                .insts
                .iter()
                .rev()
                .find_map(|inst| {
                    if let Inst::Call(call) = inst {
                        Some(match call.callee {
                            Callee::Func(id) => Some(id),
                            _ => None,
                        })
                    } else {
                        None
                    }
                })
                .flatten()
        })
        .collect();

    CompileTimeReach {
        only,
        finals: roots,
    }
}

/// The procedures only compile-time code reaches, and those of them that a run ends with and
/// no code calls: their results are frozen into the program.
#[derive(Clone, Default)]
pub(in crate::rules) struct CompileTime {
    pub(in crate::rules) only: HashSet<ProcId>,
    pub(in crate::rules) frozen: HashSet<ProcId>,
    /// The procedures that could be frozen: compile-time-only ones a run ends with.
    candidates: HashSet<ProcId>,
    /// The bodies that call a candidate.
    callers: HashSet<ProcId>,
}

impl CompileTime {
    pub(super) fn find(
        compiler: &Compiler,
        targets: &crate::rules::lifetime_targets::Universe,
        entry_module: Option<jaic::sema::ModuleId>,
    ) -> Self {
        let (only, candidates) = candidates(compiler, entry_module);
        let mut nested = HashSet::default();
        let mut callers = HashSet::default();

        for body in compiler
            .ed
            .facts()
            .into_iter()
            .flat_map(|f| f.lifetime_bodies.values())
        {
            let before = nested.len();

            nested.extend(called(body, targets, &candidates));

            if nested.len() != before {
                callers.insert(body.procedure);
            }
        }

        Self {
            only,
            frozen: candidates.difference(&nested).copied().collect(),
            candidates,
            callers,
        }
    }

    /// Whether `find` finds `self` again, with the targets `self` was found with, when the
    /// bodies `edited` are all that changed since: none of them calls a candidate, nor did.
    pub(super) fn still(
        &self,
        compiler: &Compiler,
        targets: &crate::rules::lifetime_targets::Universe,
        entry_module: Option<jaic::sema::ModuleId>,
        valid: &super::HashMap<ProcId, &super::LifetimeBody>,
        edited: &HashSet<ProcId>,
    ) -> bool {
        let (only, candidates) = candidates(compiler, entry_module);

        only == self.only
            && candidates == self.candidates
            && edited.iter().all(|id| {
                !self.callers.contains(id)
                    && called(valid[id], targets, &candidates).next().is_none()
            })
    }
}

/// The compile-time-only procedures, and those of them a run ends with.
fn candidates(
    compiler: &Compiler,
    entry_module: Option<jaic::sema::ModuleId>,
) -> (HashSet<ProcId>, HashSet<ProcId>) {
    let CompileTimeReach {
        only,
        finals: roots,
    } = compiler
        .ed
        .facts()
        .and_then(|facts| facts.lifetime_reach.clone())
        .unwrap_or_else(|| reach(compiler, entry_module));
    let candidates = only
        .iter()
        .copied()
        .filter(|id| {
            matches!(compiler.pr.procs[id.0 as usize].target, Some(ProcTarget::Func(f)) if roots.contains(&f))
        })
        .collect();

    (only, candidates)
}

/// The procedures of `candidates` that `body` calls, directly or through a value.
fn called<'a>(
    body: &'a super::LifetimeBody,
    targets: &'a crate::rules::lifetime_targets::Universe,
    candidates: &'a HashSet<ProcId>,
) -> impl Iterator<Item = ProcId> + 'a {
    body.blocks
        .iter()
        .flat_map(|b| &b.events)
        .flat_map(move |event| match event {
            super::Event::Call {
                callee, ..
            } => vec![*callee],
            super::Event::IndirectCall {
                callee,
                allocator: false,
                ..
            } => targets
                .get(body.procedure, *callee)
                .procedures
                .into_iter()
                .collect(),
            _ => Vec::new(),
        })
        .filter(|id| candidates.contains(id))
}
