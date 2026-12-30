//! The findings about pointers into storage that moved, and pointers to elements that did.
use jaic::ide::lifetimes::{LifetimeBody, LifetimeEvent as Event, LifetimeOperand};
use jaic::source::Span;

use super::effects::{End, Question, What};
use super::region::States;
use super::sweep::{DEAD, Sweep};
use super::witness::Why;
use super::{Cx, Finding, Op, Places, Projection, dead, finding};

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
    let (cx, candidate, built) = (sweep.cx, sweep.candidate, sweep.built);
    let (blocks, chains) = (&built.blocks, &built.chains);
    let region = candidate.region.unwrap();
    let resizable_only = candidate.question
        == Question::Moved {
            elements: false,
        };
    let strict_mode = cx.lifetime_mode == jacket_config::LifetimeMode::Strict;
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

        let why = Why::new(sweep, states, (i, cell), false);
        let growths: Vec<_> = why.ends.iter().map(|&(_, span)| span).collect();

        if growths.is_empty() {
            continue;
        }

        let ended = |test: &dyn Fn(&End) -> bool| {
            blocks
                .iter()
                .any(|b| matches!(&b.op, Op::End(end) if growths.contains(&end.span) && test(end)))
        };
        let logical = ended(&|end| {
            matches!(end.what, What::Elements(..)) && sweep.ends(end, &[]) == Some(DEAD)
        });

        // Physical access and logical element identity are distinct: an address alone
        // remains usable for comparisons and ownership queries after storage moves.
        if matches!(block.op, Op::ObserveValue(..)) && !logical {
            continue;
        }

        let strict = strict_mode && states.get(i).is_some_and(|s| s[cell] != DEAD);
        let region_name = named
            .get_or_insert_with(|| region_name(cx, body, &sweep.built.places, region))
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
        why.describe(sweep, states, &mut report);

        if strict_mode && ended(&|end| matches!(end.what, What::Reachable(_))) {
            report.message.push_str(
                "; unknown or foreign code may invalidate storage reachable from its arguments",
            );
        }

        for &growth in &growths {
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
