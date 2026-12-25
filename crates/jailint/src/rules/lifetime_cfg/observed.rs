//! What the candidates of one CFG ask about its blocks, indexed once.
use jaic::fxhash::{HashMap, HashSet};

use super::table::Table;
use super::{Block, Op, resources};
use crate::rules::lifetime_places::Places;

/// Each candidate finds its own blocks here, without reading those of the others.
pub(super) struct Observed {
    /// The blocks that read each cell.
    pub(super) reads: Table<usize>,
    /// The regions some block grows.
    pub(super) grown: HashSet<usize>,
    /// The blocks that change each cell.
    changes: Table<usize>,
    /// The blocks that grow or mutate each region.
    regions: Table<usize>,
    /// The blocks that replace or reach each place, and so every region under it.
    places: Table<usize>,
    /// The blocks that may forget what every cell holds, and change no state that holds nothing:
    /// barriers, and replacements through places that are not resolved.
    pub(super) clearing: Vec<usize>,
}

impl Observed {
    pub(super) fn new(blocks: &[Block], places: &Places) -> Self {
        let mut out = Self {
            reads: Table::default(),
            grown: HashSet::default(),
            changes: Table::default(),
            regions: Table::default(),
            places: Table::default(),
            clearing: Vec::new(),
        };

        for (i, block) in blocks.iter().enumerate() {
            match &block.op {
                Op::Use(cell, _)
                | Op::ObserveValue(cell, _)
                | Op::Resource(resources::Op::Read {
                    cell, ..
                }) => out.reads.add(*cell, i),
                Op::Borrow(target, ..)
                | Op::ElementBorrow(target, ..)
                | Op::LogicalBorrow(target, ..)
                | Op::PointerLoad(target, ..)
                | Op::Define(target)
                | Op::ForgetElement(target) => out.changes.add(*target, i),
                Op::Copy(pairs) => {
                    for &(target, _) in pairs {
                        out.changes.add(target, i);
                    }
                }
                Op::Grow(region, _) => {
                    out.grown.insert(*region);
                    out.regions.add(*region, i);
                }
                Op::Mutate(region, ..) | Op::MayGrow(region, _) | Op::MayMutate(region, ..) => {
                    out.regions.add(*region, i);
                }
                Op::MayReach(place, _) => out.places.add(*place, i),
                // A replacement through an unresolved place may replace anything.
                Op::Replace(place) if places.unresolved(*place) => {
                    out.clearing.push(i);
                    out.places.add(*place, i);
                }
                Op::Replace(place) => out.places.add(*place, i),
                Op::Barrier => out.clearing.push(i),
                _ => {}
            }
        }

        out.reads.sorted();
        out.changes.sorted();
        out.regions.sorted();
        out.places.sorted();
        out
    }

    /// Every block whose operation the dataflow of the candidate at `seed` depends on.
    pub(super) fn touched<'a>(
        &'a self,
        places: &'a Places,
        relevant: &'a HashMap<usize, usize>,
        region: usize,
        seed: usize,
    ) -> impl Iterator<Item = usize> + 'a {
        let above = std::iter::once(region)
            .chain(places.ancestors(region))
            .flat_map(|p| self.places.get(p));

        relevant
            .keys()
            .flat_map(|&c| self.reads.get(c).chain(self.changes.get(c)))
            .chain(above)
            .chain(self.regions.get(region))
            .chain(std::iter::once(seed))
    }
}
