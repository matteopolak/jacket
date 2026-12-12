//! Explicit contracts seed inference; checked return origins refine allocation notes.
use jaic::ide::lifetimes::LifetimeMemoryEffects;

use super::{
    Compiler, Effect, HashMap, HashSet, Kind, LifetimeBody, Path, ProcId, Root, Step, Summaries,
    Summary,
};

pub(super) fn seed(
    compiler: &Compiler,
    valid: &HashMap<ProcId, &LifetimeBody>,
    needed: Option<&HashSet<ProcId>>,
) -> Summaries {
    let mut all = Summaries::default();
    let mut ids: Vec<_> = needed.map_or_else(
        || compiler.pr.ids().collect(),
        |ids| ids.iter().copied().collect(),
    );

    ids.sort_unstable_by_key(|p| p.0);

    for id in ids {
        all.procs.insert(id, declared(compiler, valid, id).into());
    }

    all.memory = Memory::find(valid, valid.keys().copied());

    for (&callee, memory) in &all.memory.callees {
        let summary = std::sync::Arc::make_mut(all.procs.entry(callee).or_default());

        add_memory(compiler, summary, callee, *memory);
    }

    all
}

/// The summary of `id` before inference, with the memory effects calls to it have.
pub(super) fn seeded(
    compiler: &Compiler,
    valid: &HashMap<ProcId, &LifetimeBody>,
    id: ProcId,
    memory: &Memory,
) -> Summary {
    let mut summary = declared(compiler, valid, id);

    if let Some(effects) = memory.callees.get(&id) {
        add_memory(compiler, &mut summary, id, *effects);
    }

    summary
}

/// The procedures that calls declare the memory effects of (intrinsics), and the bodies of
/// those calls.
#[derive(Default, PartialEq)]
pub(super) struct Memory {
    pub(super) callees: HashMap<ProcId, LifetimeMemoryEffects>,
    pub(super) bodies: HashSet<ProcId>,
}

impl Memory {
    /// Those of `bodies` of `valid`.
    pub(super) fn find(
        valid: &HashMap<ProcId, &LifetimeBody>,
        bodies: impl IntoIterator<Item = ProcId>,
    ) -> Self {
        let mut this = Self::default();

        for (&id, body) in bodies.into_iter().filter_map(|id| valid.get_key_value(&id)) {
            for event in body.blocks.iter().flat_map(|b| &b.events) {
                if let super::Event::Call {
                    callee,
                    memory: Some(memory),
                    ..
                } = event
                {
                    this.callees.insert(*callee, *memory);
                    this.bodies.insert(id);
                }
            }
        }

        this
    }
}

/// The summary of `id` from its declaration alone.
fn declared(compiler: &Compiler, valid: &HashMap<ProcId, &LifetimeBody>, id: ProcId) -> Summary {
    let i = id.0 as usize;
    // Where a contract's effects are written: the procedure's declaration.
    let declared = super::Site::new(compiler, id, compiler.pr.procs[i].span);
    let mut summary = Summary {
        pushes_context: super::templates::pushes_context(&compiler.pr.procs[i].lit),
        ordering: super::ordering::scalar(&compiler.pr.procs[i].lit),
        ..Default::default()
    };

    if !compiler.pr.procs[i].lit.has_body() {
        summary.ordering = if compiler.proc_has_note(id, "ReturnsSmaller") {
            Some(super::ordering::Ordering::Minimum)
        } else if compiler.proc_has_note(id, "ReturnsLarger") {
            Some(super::ordering::Ordering::Maximum)
        } else {
            None
        };
        summary.observable.output |= compiler.proc_has_note(id, "WritesOutput");
        summary.observable.exit |= compiler.proc_has_note(id, "Exits");
    }

    if let Some(formal) = super::lifetime_movement::maybe_released_formal(compiler, id)
        && compiler.pr.procs[i]
            .sig
            .as_ref()
            .is_some_and(|s| formal < s.params.len())
    {
        let effect = Effect {
            target: Path {
                root: Root::Parameter(formal),
                steps: Vec::new(),
            },
            kind: Kind::Free,
            guard: None,
        };

        summary.may.insert(effect, vec![declared]);
    }

    if valid.contains_key(&id) || summary.observable.exit {
        summary.normal_return = Some(false);
    }

    if compiler.proc_has_note(id, "ValidUntilNextCall") {
        summary.returns.insert(
            0,
            (
                Path {
                    root: Root::Until(id),
                    steps: Vec::new(),
                },
                None,
            ),
        );
        let effect = Effect {
            target: Path {
                root: Root::Until(id),
                steps: Vec::new(),
            },
            kind: Kind::Advance,
            guard: None,
        };

        summary.may.insert(effect.clone(), vec![declared]);
        summary.guaranteed.insert(effect, vec![declared]);
    }

    for (formal, mutation) in super::lifetime_movement::contracts(compiler, id) {
        let effect = Effect {
            target: Path {
                root: Root::Parameter(formal),
                steps: vec![Step::Storage],
            },
            kind: Kind::Mutation(mutation),
            guard: None,
        };

        summary.may.insert(effect.clone(), vec![declared]);

        if mutation.guaranteed() {
            summary.guaranteed.insert(effect, vec![declared]);
        }
    }

    if compiler.proc_has_note(id, "GrowsArray") {
        let effect = Effect {
            target: Path {
                root: Root::Parameter(0),
                steps: vec![Step::Storage],
            },
            kind: Kind::Resize,
            guard: None,
        };

        summary.may.insert(effect.clone(), vec![declared]);
        summary.guaranteed.insert(effect, vec![declared]);
    }

    if let Some(formal) = super::lifetime_movement::released_formal(compiler, id) {
        let effect = Effect {
            target: Path {
                root: Root::Parameter(formal),
                steps: Vec::new(),
            },
            kind: Kind::Free,
            guard: None,
        };

        summary.may.insert(effect.clone(), vec![declared]);
        summary.guaranteed.insert(effect, vec![declared]);
    }

    for (formal, key, result) in super::lifetime_movement::borrowed(compiler, id) {
        let path = Path {
            root: Root::Parameter(formal),
            steps: vec![Step::Storage],
        };

        summary.returns.insert(result, (path.clone(), None));
        summary.elements.insert(result, (path, key));
    }

    for (note, root) in [
        ("Allocates", Root::Heap),
        ("TempAllocates", Root::Temporary),
    ] {
        if note == "Allocates" && compiler.pr.procs[i].lit.has_body() {
            continue;
        }

        let indices = super::lifetime_movement::result_indices(compiler, id, note);

        if !compiler.pr.procs[i].lit.has_body() && !indices.is_empty() {
            summary.allocation_effects.insert((root.clone(), None));
        }

        for index in indices {
            summary.returns.insert(
                index,
                (
                    Path {
                        root: root.clone(),
                        steps: Vec::new(),
                    },
                    None,
                ),
            );
        }
    }

    if compiler.proc_has_note(id, "TemporaryStorageMark") {
        summary.returns.insert(
            0,
            (
                Path {
                    root: Root::Watermark,
                    steps: Vec::new(),
                },
                None,
            ),
        );
    }

    for (note, kind, root) in [
        (
            "ResetsTemporaryStorage",
            Kind::ResetTemporary,
            Root::Temporary,
        ),
        (
            "RestoresTemporaryStorage",
            Kind::RestoreTemporary,
            Root::Parameter(0),
        ),
    ] {
        if compiler.proc_has_note(id, note) {
            let e = Effect {
                target: Path {
                    root,
                    steps: Vec::new(),
                },
                kind,
                guard: None,
            };

            summary.may.insert(e.clone(), vec![declared]);
            summary.guaranteed.insert(e, vec![declared]);
        }
    }

    summary
}

/// `memory`, the effects calls to `callee` declare, in its summary.
fn add_memory(
    compiler: &Compiler,
    summary: &mut Summary,
    callee: ProcId,
    memory: LifetimeMemoryEffects,
) {
    summary.memory = Some(memory);

    for formal in 0..8 {
        if memory.writes & (1 << formal) != 0 {
            summary.may.insert(
                Effect {
                    target: Path {
                        root: Root::Parameter(formal),
                        steps: Vec::new(),
                    },
                    kind: Kind::Write,
                    guard: None,
                },
                vec![super::Site::new(
                    compiler,
                    callee,
                    compiler.pr.procs[callee.0 as usize].span,
                )],
            );
        }

        if (memory.reads | memory.writes) & (1 << formal) != 0 {
            summary.may_reads.insert(Path {
                root: Root::Parameter(formal),
                steps: Vec::new(),
            });
        }
    }
}
