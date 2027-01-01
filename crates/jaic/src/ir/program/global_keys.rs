//! The names of globals once the program is whole. Until then `Program::add_global` tells
//! globals that are alike apart by the order they were made in, and one that points into a
//! cycle is keyed by what the cycle's globals were called at the time. A build that takes code
//! from a cache makes globals in another order, so neither may show in what is written.
use std::hash::{Hash, Hasher};

use super::Program;
use crate::fxhash::{FxHasher, HashMap};
use crate::ir::{FuncOrigin, GlobalId, Inst, RelocTarget};

/// Where each global stands among the globals its pointers lead to.
struct Layers {
    /// 0 for a global that points at no other, one more than the highest it points at
    /// otherwise. The globals of a cycle (that lead to each other) share one.
    layer: Vec<u32>,
    /// The cycle a global is in, as one of its globals, or `u32::MAX`.
    cycle: Vec<u32>,
}

impl Program {
    /// Names the globals again by what they are and what uses them. A global's key is made of
    /// the keys of the globals it points at, so they are named layer by layer. Globals alike in
    /// all of their content are numbered in the order of what uses them ([`Self::global_uses`]);
    /// those that nothing tells apart are interchangeable, so their order shows nowhere.
    pub fn settle_global_keys(&mut self) {
        let layers = self.global_layers();
        let mut by_layer: Vec<u32> = (0..self.globals.len() as u32).collect();

        by_layer.sort_by_key(|&g| layers.layer[g as usize]);

        let pointing = by_layer.partition_point(|&g| layers.layer[g as usize] == 0);
        let data = self.misnamed_classes(&by_layer[..pointing], &layers);
        let mut wanted: Vec<bool> = layers.layer.iter().map(|&layer| layer > 0).collect();

        for &member in data.iter().flat_map(|(_, members)| members) {
            wanted[member as usize] = true;
        }

        let uses = self.global_uses(&wanted);

        self.alike_globals.clear();
        self.name_classes(data, &uses);

        for layer in by_layer[pointing..]
            .chunk_by(|&a, &b| layers.layer[a as usize] == layers.layer[b as usize])
        {
            let classes = self.misnamed_classes(layer, &layers);

            self.name_classes(classes, &uses);
        }
    }

    /// The `globals` of one layer that may need another name, by content and in the order of it:
    /// those alike in all of it, and a lone one that does not hold its content's own key.
    fn misnamed_classes(&self, globals: &[u32], layers: &Layers) -> Vec<(u64, Vec<u32>)> {
        let mut keyed: Vec<(u64, u32)> = Vec::with_capacity(globals.len());
        let mut cycles: HashMap<u32, Vec<u32>> = HashMap::default();

        for &g in globals {
            match layers.cycle[g as usize] {
                u32::MAX => keyed.push((self.global_content_key(&self.globals[g as usize]), g)),
                cycle => cycles.entry(cycle).or_default().push(g),
            }
        }

        for members in cycles.values() {
            self.key_cycle(members, layers, &mut keyed);
        }

        keyed.sort_unstable();
        keyed
            .chunk_by(|a, b| a.0 == b.0)
            .filter(|class| class.len() > 1 || self.global_keys[class[0].1 as usize] != class[0].0)
            .map(|class| (class[0].0, class.iter().map(|&(_, g)| g).collect()))
            .collect()
    }

    /// Adds the content key of each of `members`, the globals of one cycle, to `keyed`. No key
    /// of theirs is settled first, so a pointer to another member counts as that one's content
    /// without the cycle, and what the whole cycle holds is part of each key.
    fn key_cycle(&self, members: &[u32], layers: &Layers, keyed: &mut Vec<(u64, u32)>) {
        let cycle = layers.cycle[members[0] as usize];
        let inside = |id: GlobalId| layers.cycle[id.0 as usize] == cycle;
        let key_of = |id: GlobalId| self.global_keys[id.0 as usize];
        let alone: HashMap<u32, u64> = members
            .iter()
            .map(|&g| {
                let key = self.content_key_by(&self.globals[g as usize], |id| {
                    if inside(id) {
                        0
                    } else {
                        key_of(id)
                    }
                });

                (g, key)
            })
            .collect();
        let mut held: Vec<u64> = alone.values().copied().collect();

        held.sort_unstable();

        let held = hash_of(&held);

        for &g in members {
            let key = self.content_key_by(&self.globals[g as usize], |id| {
                alone.get(&id.0).copied().unwrap_or_else(|| key_of(id))
            });

            keyed.push((hash_of(&(key, held)), g));
        }
    }

    fn name_classes(&mut self, classes: Vec<(u64, Vec<u32>)>, uses: &[u64]) {
        for &member in classes.iter().flat_map(|(_, members)| members) {
            self.used_global_keys
                .remove(&self.global_keys[member as usize]);
        }

        for (content, mut members) in classes {
            members.sort_unstable_by_key(|&g| (uses[g as usize], g));

            for g in members {
                self.global_keys[g as usize] = self.claim_global_key(content);
            }
        }
    }

    /// The layers of the globals and their cycles (Tarjan's strongly connected components, with
    /// an explicit stack: a global is done after all it points at).
    fn global_layers(&self) -> Layers {
        const UNSEEN: u32 = u32::MAX;

        let count = self.globals.len();
        let mut layers = Layers {
            layer: vec![0; count],
            cycle: vec![u32::MAX; count],
        };
        let mut index = vec![UNSEEN; count];
        let mut low = vec![0u32; count];
        let mut open = vec![false; count];
        let mut next_index = 0;
        let mut path: Vec<usize> = Vec::new();
        let mut walk: Vec<(usize, usize)> = Vec::new();

        for start in 0..count {
            if index[start] == UNSEEN {
                walk.push((start, 0));
            }

            while let Some((g, reloc)) = walk.last_mut() {
                let g = *g;

                if *reloc == 0 {
                    index[g] = next_index;
                    low[g] = next_index;
                    next_index += 1;
                    open[g] = true;
                    path.push(g);
                }

                let targets = &self.globals[g].relocs[*reloc..];
                let unseen = targets.iter().position(|reloc| {
                    let RelocTarget::Global(t) = reloc.target else {
                        return false;
                    };
                    let t = t.0 as usize;

                    if index[t] == UNSEEN {
                        return true;
                    }

                    if open[t] {
                        low[g] = low[g].min(index[t]);
                    }

                    false
                });

                if let Some(at) = unseen {
                    let RelocTarget::Global(t) = targets[at].target else {
                        unreachable!("only a pointer to a global is unseen");
                    };

                    *reloc += at + 1;
                    walk.push((t.0 as usize, 0));

                    continue;
                }

                walk.pop();

                if let Some(&(parent, _)) = walk.last() {
                    low[parent] = low[parent].min(low[g]);
                }

                if low[g] == index[g] {
                    let first = path.iter().rposition(|&member| member == g).unwrap_or(0);

                    self.close_group(&path[first..], &mut layers);

                    for member in path.drain(first..) {
                        open[member] = false;
                    }
                }
            }
        }

        layers
    }

    /// Settles the layer of `group`, globals that lead to each other or one alone. What else
    /// they point at is settled.
    fn close_group(&self, group: &[usize], layers: &mut Layers) {
        let mut layer = 0;
        let mut cycle = group.len() > 1;

        for &g in group {
            for reloc in &self.globals[g].relocs {
                if let RelocTarget::Global(t) = reloc.target {
                    cycle |= t.0 as usize == g;
                    layer = layer.max(layers.layer[t.0 as usize] + 1);
                }
            }
        }

        for &g in group {
            layers.layer[g] = layer;

            if cycle {
                layers.cycle[g] = group[0] as u32;
            }
        }
    }

    /// What tells each global that `wanted` marks apart from the globals alike in all of its
    /// content, whatever order they were made in, as one hash: where functions use it, or, for
    /// one that only globals point at, the hashes of those nearest to a function and the place
    /// of the pointer in each. 0 for a global that no function leads to. Code that only ran at
    /// compile time is not part of the output, and a body kept from an earlier compile does not
    /// make it again: it tells nothing apart.
    fn global_uses(&self, wanted: &[bool]) -> Vec<u64> {
        let mut uses = vec![0; self.globals.len()];
        // The global, what uses it, and where in that.
        let mut found: Vec<(u32, u64, u64)> = Vec::new();

        for (f, func) in self.funcs.iter().enumerate() {
            let Some(func) = func else {
                continue;
            };

            if func.origin != FuncOrigin::Procedure {
                continue;
            }

            for (b, block) in func.blocks.iter().enumerate() {
                for (i, inst) in block.insts.iter().enumerate() {
                    if let Inst::GlobalAddr {
                        global, ..
                    } = inst
                        && wanted[global.0 as usize]
                    {
                        found.push((global.0, self.func_keys[f], ((b as u64) << 32) | i as u64));
                    }
                }
            }
        }

        while !found.is_empty() {
            found.sort_unstable();

            for used in found.chunk_by(|a, b| a.0 == b.0) {
                uses[used[0].0 as usize] =
                    hash_of(&used.iter().map(|u| (u.1, u.2)).collect::<Vec<_>>());
            }

            let mut reached: Vec<u32> = found.drain(..).map(|(g, ..)| g).collect();

            reached.dedup();

            for g in reached {
                for reloc in &self.globals[g as usize].relocs {
                    if let RelocTarget::Global(t) = reloc.target
                        && wanted[t.0 as usize]
                        && uses[t.0 as usize] == 0
                    {
                        let place = hash_of(&(reloc.offset, reloc.addend));

                        found.push((t.0, uses[g as usize], place));
                    }
                }
            }
        }

        uses
    }
}

fn hash_of(value: &impl Hash) -> u64 {
    let mut hasher = FxHasher::default();

    value.hash(&mut hasher);
    hasher.finish()
}
