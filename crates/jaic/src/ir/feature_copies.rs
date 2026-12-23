//! Copies of `inline` procedures for the CPU features of the code they are inlined into.
//!
//! Some intrinsics (`ByteLookup`, the SHA ones) are lowered to different instructions by what the
//! function holding them may use. An `inline` procedure is lowered on its own, with the build's
//! features, before the backend inlines it, so a `#target_features` caller would get the build's
//! instructions. [`add_feature_copies`] gives each such caller a copy that has its features.

//!
//! Only the LLVM backend needs it. The direct and Cranelift backends look bytes up one at a time on
//! x86-64 whatever a procedure's features are.

use std::hash::{Hash, Hasher};

use super::{Callee, Func, FuncId, InlineHint, Inst, Intrinsic, Linkage, Program};
use crate::fxhash::{FxHasher, HashMap};

/// Retargets the calls of `#target_features` functions into `inline` functions, direct or through
/// other `inline` ones, to copies that have the caller's features, where such a call reaches an
/// intrinsic the features matter to. `adds` says whether a feature list gives more than the build
/// already has: a caller whose list does not is left alone. A procedure called through its address
/// keeps the build's features, as nothing inlines it. Running it again changes nothing.
pub fn add_feature_copies(program: &mut Program, adds: &dyn Fn(&str) -> bool) {
    let mut matters = Matters::of(program);
    let mut work: Vec<FuncId> = program
        .funcs
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            f.as_ref().is_some_and(|f| {
                callees(f).any(|c| matters.contains(c))
                    && f.target_features.as_deref().is_some_and(adds)
            })
        })
        .map(|(i, _)| FuncId(i as u32))
        .collect();
    // By the callee and the features its copy has, so that a recursive procedure ends at the copy
    // it is in.
    let mut copies: HashMap<(FuncId, String), FuncId> = HashMap::default();

    while let Some(caller) = work.pop() {
        // A clone, so that a recursive procedure finds itself in its slot.
        let Some(mut func) = program.funcs[caller.0 as usize].clone() else {
            continue;
        };
        let features = func.target_features.clone().unwrap_or_default();

        for inst in func.blocks.iter_mut().flat_map(|b| &mut b.insts) {
            let Inst::Call(call) = inst else {
                continue;
            };
            let Callee::Func(callee) = call.callee else {
                continue;
            };

            if !matters.contains(callee) {
                continue;
            }

            let own = program.funcs[callee.0 as usize]
                .as_ref()
                .and_then(|f| f.target_features.clone());
            let all = union(own.as_deref(), &features);

            if own.as_deref() == Some(all.as_str()) {
                continue;
            }

            let copy = *copies.entry((callee, all)).or_insert_with_key(|(_, all)| {
                let copy = copy_of(program, callee, all);

                matters.add(copy);
                work.push(copy);
                copy
            });

            call.callee = Callee::Func(copy);
        }

        program.funcs[caller.0 as usize] = Some(func);
    }
}

/// The two comma-separated feature lists as one, each name once, `own` first.
fn union(own: Option<&str>, more: &str) -> String {
    let mut all: Vec<&str> = Vec::new();

    for name in own
        .into_iter()
        .flat_map(|own| own.split(','))
        .chain(more.split(','))
    {
        if !all.contains(&name) {
            all.push(name);
        }
    }

    all.join(",")
}

/// A copy of the `inline` function `id` with the features `features`.
fn copy_of(program: &mut Program, id: FuncId, features: &str) -> FuncId {
    let index = id.0 as usize;
    let mut key = FxHasher::default();

    (program.func_keys[index], features).hash(&mut key);
    let mut func = program.funcs[index]
        .clone()
        .expect("only functions with a body are copied");
    let copy = program.reserve_func(program.func_names[index].clone(), key.finish());

    func.target_features = Some(features.to_owned());
    func.linkage = Linkage::Internal;
    program.funcs[copy.0 as usize] = Some(func);

    copy
}

fn callees(func: &Func) -> impl Iterator<Item = FuncId> {
    func.blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter_map(|inst| match inst {
            Inst::Call(call) => match call.callee {
                Callee::Func(id) => Some(id),
                _ => None,
            },
            _ => None,
        })
}

/// The `inline` functions that hold an intrinsic whose lowering depends on the features, or call
/// one that does.
struct Matters(Vec<bool>);

impl Matters {
    fn of(program: &Program) -> Self {
        let inline = |f: &&Func| f.inline == InlineHint::Always;
        let mut found: Vec<bool> = program
            .funcs
            .iter()
            .map(|f| {
                f.as_ref().filter(inline).is_some_and(|f| {
                    f.blocks.iter().flat_map(|b| &b.insts).any(|inst| {
                        matches!(inst, Inst::Intrinsic(call) if matches!(
                            call.op,
                            Intrinsic::ByteLookup(_) | Intrinsic::X86Sha(..) | Intrinsic::ArmSha(_)
                        ))
                    })
                })
            })
            .collect();

        // Chains of inline procedures are short, so a few passes settle it.
        loop {
            let mut changed = false;

            for (i, f) in program.funcs.iter().enumerate() {
                if !found[i]
                    && let Some(f) = f.as_ref().filter(inline)
                    && callees(f).any(|c| found[c.0 as usize])
                {
                    found[i] = true;
                    changed = true;
                }
            }

            if !changed {
                return Self(found);
            }
        }
    }

    fn contains(&self, id: FuncId) -> bool {
        self.0[id.0 as usize]
    }

    /// A copy of a function that matters. It may already call copies, which a further copy of
    /// it has to replace in turn.
    fn add(&mut self, copy: FuncId) {
        self.0.resize(copy.0 as usize + 1, false);
        self.0[copy.0 as usize] = true;
    }
}
