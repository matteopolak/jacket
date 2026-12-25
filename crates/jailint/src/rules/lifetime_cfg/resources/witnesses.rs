//! The releases a finding points at.
use super::{CfgOp, Cx, HashMap, HashSet, Model, Op, Origin, Span, States, VecDeque, kills};

/// The nearest releases before `use_at` on each path, with where each is written.
pub(super) fn witnesses(
    model: &Model,
    states: &States<'_>,
    relevant: &HashMap<usize, usize>,
    use_at: usize,
    kind: Origin,
    region: Option<usize>,
    cx: &Cx,
) -> Vec<(usize, Span)> {
    let index = |c: usize| relevant.get(&c).copied();
    let mut queue: VecDeque<_> = states.predecessors(use_at).iter().copied().collect();
    let mut seen = HashSet::default();
    let mut result = Vec::new();

    while let Some(i) = queue.pop_front() {
        if !seen.insert(i) {
            continue;
        }

        let Some(state) = states.get(i) else {
            continue;
        };

        if let CfgOp::Resource(op) = &model.blocks[i].op
            && kills(
                cx,
                op,
                kind,
                region,
                &state[..=super::retained::born(relevant.len(), kind)],
                &index,
            )
        {
            let (Op::Free {
                span: site, ..
            }
            | Op::FreeRegion {
                span: site, ..
            }
            | Op::MayFree {
                span: site, ..
            }
            | Op::MayRegion {
                span: site, ..
            }
            | Op::Advance(_, site)
            | Op::MayAdvance(_, site)
            | Op::MayReset(site)
            | Op::MayRestore(_, site)
            | Op::Reset(site)
            | Op::Restore(_, site)
            | Op::ScopeEnd(_, site)
            | Op::StatementEnd(site)) = *op
            else {
                unreachable!()
            };

            result.push((i, site));

            continue;
        }

        queue.extend(states.predecessors(i));
    }

    result.sort_by_key(|(_, s)| (s.file.0, s.start, s.end));
    result.dedup_by_key(|(_, s)| *s);
    result
}
