//! Lower selected events into common storage, resource and logical-element operations.
use std::cell::OnceCell;

use super::effects::Effect;
use super::exposed::exposed;
use super::index::{Index, covered_loads};
use super::lower::{Chains, Lower};
use super::region::Graph;
use super::{Block, Cells, Cx, HashSet, LifetimeBody, Op, Places, Prepared, Site, Summaries};

/// One procedure's lowered CFG with the places, cells and call chains its operations name, and
/// what every candidate asks about it.
pub(super) struct Built {
    pub(super) blocks: Vec<Block>,
    pub(super) places: Places,
    pub(super) cells: Cells,
    pub(super) chains: Chains,
    pub(super) graph: Graph,
    pub(super) index: Index,
    /// `index.clearing` as the numbers of `graph`.
    pub(super) clearing: Vec<usize>,
    /// For each cell, the cells that receive a copy of it.
    pub(super) forward: Vec<Vec<usize>>,
    /// See [`covered_loads`].
    pub(super) covered: Vec<bool>,
    /// The places whose address went where the analysis cannot follow it.
    pub(super) exposures: HashSet<usize>,
}

/// One procedure's prepared definitions and CFG, made when the first rule asks and read by
/// every rule after it (see `super::findings`).
pub(super) struct Procedure<'a> {
    pub(super) body: &'a LifetimeBody,
    pub(super) summaries: &'a Summaries,
    prepared: OnceCell<Prepared<'a>>,
    built: OnceCell<Built>,
}

impl<'a> Procedure<'a> {
    pub(super) fn new(body: &'a LifetimeBody, summaries: &'a Summaries) -> Self {
        Self {
            body,
            summaries,
            prepared: OnceCell::new(),
            built: OnceCell::new(),
        }
    }

    pub(super) fn prepared(&self, cx: &Cx<'a>) -> &Prepared<'a> {
        self.prepared
            .get_or_init(|| Prepared::for_body(cx.compiler, self.body, self.summaries))
    }

    /// The CFG. After a stop request (`jaic::interrupt`) it may be incomplete; the caller
    /// must check `jaic::interrupt::fired()` before using it.
    pub(super) fn built(&self, cx: &Cx<'a>) -> &Built {
        self.built.get_or_init(|| cfg(cx, self))
    }
}

fn cfg<'a>(cx: &Cx<'a>, procedure: &Procedure<'a>) -> Built {
    let body = procedure.body;
    let mut places = Places::new(cx.compiler, body);
    let mut cells = Cells::default();
    let mut chains = Chains::default();
    let blocks = build(
        cx,
        body,
        procedure.prepared(cx),
        &mut places,
        &mut cells,
        procedure.summaries,
        &mut chains,
    );

    if jacket_config::env::LIFETIME_STATS.is_set() {
        eprintln!(
            "lifetime-cfg-build file={} proc={} events={} blocks={}",
            cx.compiler.src.sources.get(cx.file).path,
            body.procedure.0,
            body.blocks.iter().map(|b| b.events.len()).sum::<usize>(),
            blocks.len()
        );
    }

    let graph = Graph::new(&blocks);
    let index = Index::new(&blocks, &places, &cells);
    let exposures = exposed(cx, procedure, &mut places);

    Built {
        clearing: graph.numbers(index.clearing.iter().copied()),
        forward: copy_targets(cells.ids.len(), &blocks),
        covered: covered_loads(&blocks),
        blocks,
        places,
        cells,
        chains,
        graph,
        index,
        exposures,
    }
}

fn copy_targets(cells: usize, blocks: &[Block]) -> Vec<Vec<usize>> {
    let mut forward = vec![Vec::new(); cells];

    for (_, effect) in blocks.iter().flat_map(|b| b.op.effects()) {
        match effect {
            Effect::Loads(target, source) => forward[source].push(target),
            Effect::Copies(pairs) => {
                for &(target, source) in pairs {
                    forward[source].push(target);
                }
            }
            _ => {}
        }
    }

    forward
}

fn build(
    cx: &Cx,
    body: &LifetimeBody,
    prepared: &Prepared<'_>,
    places: &mut Places,
    cells: &mut Cells,
    summaries: &Summaries,
    chains: &mut Chains,
) -> Vec<Block> {
    let mut lower = Lower::new(cx, body, prepared, places, cells, summaries, chains);
    let mut blocks: Vec<_> = body
        .blocks
        .iter()
        .map(|_| Block {
            op: Op::Nop,
            next: Vec::new(),
            site: None,
        })
        .collect();
    let mut ranges = vec![Vec::new(); body.blocks.len()];

    for range in &body.source_ranges {
        ranges[range.block].push(range);
    }

    for (i, block) in body.blocks.iter().enumerate() {
        if jaic::interrupt::should_stop() {
            return blocks;
        }

        let mut previous = i;
        let mut range_index = 0;

        for (ordinal, event) in block.events.iter().enumerate() {
            while ranges[i]
                .get(range_index)
                .is_some_and(|r| r.end_event <= ordinal)
            {
                range_index += 1;
            }

            let site = ranges[i]
                .get(range_index)
                .filter(|r| r.first_event <= ordinal && ordinal < r.end_event)
                .map(|r| r.site);
            let ops = lower.event(
                event,
                Site {
                    block: i,
                    event: ordinal,
                },
            );

            for op in ops {
                let index = blocks.len();

                blocks.push(Block {
                    op,
                    next: Vec::new(),
                    site,
                });

                if !matches!(blocks[previous].op, Op::Stop) {
                    blocks[previous].next.push(index);
                }

                previous = index;
            }
        }

        if block.normal_return && !matches!(blocks[previous].op, Op::Stop) {
            let index = blocks.len();

            blocks.push(Block {
                op: Op::Exit,
                next: Vec::new(),
                site: None,
            });
            blocks[previous].next.push(index);
            previous = index;
        }

        if !matches!(blocks[previous].op, Op::Stop) {
            blocks[previous].next.clone_from(&block.successors);
        }
    }

    let mut blocks = super::paths::feasible_paths(blocks, body);

    super::capacity::refine(cx, body, &mut blocks);
    blocks
}
