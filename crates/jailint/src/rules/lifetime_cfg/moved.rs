//! The findings about pointers into storage that moved, and pointers to elements that did.
use std::collections::VecDeque;

use jaic::fxhash::HashSet;
use jaic::ide::lifetimes::{LifetimeBody, LifetimeEvent as Event, LifetimeOperand};
use jaic::source::Span;

use super::effects::{End, Question, What};
use super::region::States;
use super::sweep::{Before, DEAD, Sweep};
use super::{Cx, Finding, Op, Places, Projection, dead, finding};

/// Places whose address is taken without a call that is known to keep it valid.
/// What the source calls the place `region`.
fn region_name(cx: &Cx, body: &LifetimeBody, places: &Places, region: usize) -> String {
    let (root, path) = &places.paths[region];
    let mut name = (body.blocks.iter().flat_map(|b| &b.events))
        .find_map(|event| match event {
            Event::Expression {
                operand: LifetimeOperand::Place(place),
                entity: Some(id),
                ..
            } if *place == root.0 => Some(cx.compiler.entity(*id).name.as_str()),
            _ => None,
        })
        .unwrap_or("storage")
        .to_owned();

    for projection in path {
        match projection {
            Projection::Field(field) => {
                name.push('.');
                name.push_str(field.as_str());
            }
            Projection::Element(index) => name.push_str(&format!("[{index}]")),
            Projection::DynamicElement(_) => name.push_str("[?]"),
            Projection::Deref => {}
        }
    }

    name
}

pub(super) fn emit(
    sweep: &Sweep<'_>,
    body: &LifetimeBody,
    states: &States<'_>,
    out: &mut Vec<Finding>,
) {
    let (cx, candidate, built) = (sweep.cx, sweep.candidate, sweep.model.built);
    let (blocks, chains) = (&built.blocks, &built.chains);
    let region = candidate.region.unwrap();
    let resizable_only = candidate.question
        == Question::Moved {
            elements: false,
        };
    let mut named = None;
    let mut reports: Vec<Finding> = Vec::new();

    for i in states.swept() {
        let block = &blocks[i];
        let Some((id, at)) = block.op.observed() else {
            continue;
        };
        let source = at;
        let at = if at.file == cx.file {
            at
        } else if let Some(site) = block.site.filter(|s| s.file == cx.file) {
            site
        } else {
            continue;
        };
        let Some(cell) = sweep.at(id) else {
            continue;
        };

        if states.get(i).is_none_or(|s| !dead(cx, s[cell])) {
            continue;
        }

        let growths = invalidation_cut(sweep, states, i, cell);

        if growths.is_empty() {
            continue;
        }

        let logical = growths.iter().any(|at| {
            blocks.iter().any(|b| {
                matches!(&b.op, Op::End(end) if end.span == *at
                    && matches!(end.what, What::Elements(..))
                    && sweep.ends(end, &[]) == Some(DEAD))
            })
        });

        // Physical access and logical element identity are distinct: an address alone
        // remains usable for comparisons and ownership queries after storage moves.
        if matches!(block.op, Op::ObserveValue(..)) && !logical {
            continue;
        }

        let strict = cx.lifetime_mode == jacket_config::LifetimeMode::Strict
            && states.get(i).is_some_and(|s| s[cell] != DEAD);
        let region_name = named
            .get_or_insert_with(|| region_name(cx, body, &sweep.model.places, region))
            .as_str();
        let explanation = if strict {
            format!(
                "strict mode: `{}` may outlive the storage or element it refers to along a bad path",
                cx.src(at)
            )
        } else if logical {
            format!(
                "`{}` refers to an element in `{region_name}` whose identity is invalidated on every path to this use",
                cx.src(at)
            )
        } else if resizable_only && growths.len() == 1 {
            format!(
                "`{}` points into `{region_name}`, which `{}` may have moved by now",
                cx.src(at),
                cx.src(growths[0]).split('(').next().unwrap_or("the call")
            )
        } else if growths.len() == 1 {
            format!(
                "`{}` points into `{region_name}`, which may be resized: {}",
                cx.src(at),
                cx.compiler.src.sources.snippet(growths[0]).trim()
            )
        } else {
            format!(
                "`{}` points into `{region_name}`; every path to this use passes one of {} invalidating calls",
                cx.src(at),
                growths.len()
            )
        };
        let mut report = finding(
            at,
            explanation,
            Some(
                if logical {
                    "take the pointer again after the operation, or keep a stable key instead"
                } else if resizable_only {
                    "take the pointer again after the array has grown, or keep the index instead"
                } else {
                    "take the pointer again after growth, or store an index instead"
                }
                .into(),
            ),
        );

        report.strict = strict;
        report.label = Some(
            if logical {
                "pointer used here after its element was moved or removed"
            } else {
                "pointer used here after its storage was invalidated"
            }
            .into(),
        );

        if source != at {
            report
                .secondary
                .push((source, "expanded code uses the pointer here".into()));
        }

        report
            .secondary
            .push((candidate.span, "pointer derived here".into()));
        super::witness::targets(cx, sweep.model, &growths, &mut report);

        if cx.lifetime_mode == jacket_config::LifetimeMode::Strict {
            let (decisions, count) = super::witness::strict_path(sweep, states, i, cell, &growths);

            report
                .message
                .push_str(&format!("; shortest bad path shown ({count})"));

            for (site, taken) in decisions {
                report.secondary.push((
                    site,
                    format!("shortest bad path takes this condition as {taken}"),
                ));
            }

            if growths.iter().any(|s| {
                blocks
                    .iter()
                    .any(|b| matches!(&b.op, Op::End(End { what: What::Reachable(_), span, .. }) if span == s))
            }) {
                report.message.push_str(
                    "; unknown or foreign code may invalidate storage reachable from its arguments",
                );
            }
        }

        for growth in growths {
            if let Some(chain) = chains.get(&(growth, region)) {
                for &(site, call) in chain {
                    if site == Span::NONE {
                        report
                            .message
                            .push_str(" (inferred chain truncated in the middle)");
                    } else if site != growth && call {
                        report
                            .secondary
                            .push((site, "invalidation inferred through this call".into()));
                    }
                }
            }

            report.secondary.push((
                growth,
                if logical {
                    format!("`{region_name}` element moved or removed here")
                } else {
                    format!("`{region_name}` storage invalidated here")
                },
            ));
        }

        if !reports.iter().any(|f| {
            f.start >= at.start as usize
                && f.end <= at.end as usize
                && f.secondary == report.secondary
        }) {
            reports.push(report);
        }
    }

    out.extend(reports);
}

/// Follow the used value backwards through simultaneous copies. A later growth of a rebound
/// descriptor cannot explain a pointer that was already dead: only ends that found it alive
/// contribute.
fn invalidation_cut(
    sweep: &Sweep<'_>,
    states: &States<'_>,
    use_at: usize,
    use_cell: usize,
) -> Vec<Span> {
    let mut seen = HashSet::default();
    let mut queue = VecDeque::from([(use_at, use_cell)]);
    let mut spans = Vec::new();

    while let Some((i, cell)) = queue.pop_front() {
        if !seen.insert((i, cell)) {
            continue;
        }

        if let Op::End(end) = &sweep.model.built.blocks[i].op
            && let Some(state) = states.get(i)
            && sweep.ends(end, state) == Some(DEAD)
        {
            if state[cell] & sweep.living(end) != 0 {
                spans.push(end.span);
            }

            if state[cell] & DEAD == 0 {
                continue;
            }
        }

        let (Before::Cell(cell) | Before::Start(Some(cell))) = sweep.before(i, cell) else {
            continue;
        };

        queue.extend(
            (states.predecessors(i).iter())
                .filter(|&&p| states.get(p).is_some())
                .map(|&p| (p, cell)),
        );
    }

    spans.sort_unstable_by_key(|s| (s.file.0, s.start, s.end));
    spans.dedup();
    spans
}
