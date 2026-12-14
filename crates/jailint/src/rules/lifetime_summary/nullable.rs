//! A null argument, or an array with no capacity, has no live allocation. Excluding only its
//! empty edge permits nullable cleanup wrappers without turning unrelated conditions into releases.
use jaic::ir::CmpOp;

use super::{Effect, Event, HashSet, Kind, Path, Procs, Resolver, Step};

impl Resolver<'_> {
    pub(super) fn nullable_guarantee(
        &self,
        effects: &[Vec<(Effect, Vec<super::Site>)>],
        target: &Effect,
        all: &Procs,
    ) -> Option<Vec<super::Site>> {
        if target.kind != Kind::Free {
            return None;
        }

        let comparisons = self
            .comparisons
            .get_or_init(|| self.body.comparisons.iter().map(|c| (c.value, c)).collect());
        let mut skipped = HashSet::default();

        for (i, block) in self.body.blocks.iter().enumerate() {
            for event in &block.events {
                let Event::Branch {
                    condition,
                    then_block,
                    else_block,
                    ..
                } = event
                else {
                    continue;
                };

                if then_block == else_block {
                    continue;
                }

                let Some(cmp) = comparisons.get(condition) else {
                    continue;
                };

                let value = if cmp.right_constant == Some(0) {
                    cmp.left
                } else if cmp.left_constant == Some(0) {
                    cmp.right
                } else {
                    continue;
                };
                let zero = match cmp.op {
                    CmpOp::Eq => *then_block,
                    CmpOp::Ne => *else_block,
                    _ => continue,
                };

                let nothing_allocated = if cmp.ty == jaic::ir::Ty::Ptr {
                    self.value(value, all).as_ref() == Some(&target.target)
                } else {
                    self.is_zero_capacity_of(value, target, all)
                };

                if nothing_allocated {
                    skipped.insert((i, zero));
                }
            }
        }

        if skipped.is_empty() {
            return None;
        }

        super::flow::guaranteed_except(self.body, effects, target, &skipped)
    }

    /// Whether `value` is the `allocated` capacity of the array whose storage `target` frees
    /// (`array.allocated` for `array.data`): an array with no capacity owns no allocation, as a
    /// null pointer does.
    fn is_zero_capacity_of(&self, value: super::Val, target: &Effect, all: &Procs) -> bool {
        let [base @ .., Step::Field(storage), Step::Deref] = target.target.steps.as_slice() else {
            return false;
        };

        if storage.as_str() != "data" {
            return false;
        }

        let mut capacity = base.to_vec();

        capacity.push(Step::Field(jaic::intern::Sym::intern("allocated")));

        self.value(value, all).as_ref()
            == Some(&Path {
                root: target.target.root.clone(),
                steps: capacity,
            })
    }
}
