//! The releases a finding points at.
use super::{HashSet, Op, Span, States, Sweep, VecDeque};

/// The nearest ends of the candidate before `use_at` on each path, with where each is written.
pub(super) fn witnesses(
    sweep: &Sweep<'_>,
    states: &States<'_>,
    use_at: usize,
) -> Vec<(usize, Span)> {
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

        match &sweep.model.built.blocks[i].op {
            Op::End(end) if sweep.ends(end, state).is_some() => result.push((i, end.span)),
            _ => queue.extend(states.predecessors(i)),
        }
    }

    result.sort_by_key(|(_, s)| (s.file.0, s.start, s.end));
    result.dedup_by_key(|(_, s)| *s);
    result
}
