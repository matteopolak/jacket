//! Effect sets and the site chains that explain them.
use jaic::fxhash::HashMap;

use super::{Effect, Kind, MAX_CHAIN, Site};

pub(super) fn insert(
    map: &mut HashMap<Effect, Vec<Site>>,
    effect: Effect,
    chain: Vec<Site>,
) -> bool {
    // Unknown reaches everything below its target; a parent write already forgets all
    // descendant places. Retain an antichain instead of enumerating redundant recursive
    // field paths. Allocation-specific resize/free effects deliberately do not use this.
    let covers = |a: &Effect, b: &Effect| {
        a.kind == b.kind
            && (a.guard.is_none() || a.guard == b.guard)
            && a.target.root == b.target.root
            && b.target.steps.starts_with(&a.target.steps)
    };

    if matches!(effect.kind, Kind::Unknown | Kind::Write) {
        if map.keys().any(|old| *old != effect && covers(old, &effect)) {
            return false;
        }

        map.retain(|old, _| *old == effect || !covers(&effect, old));
    }

    let prefer = map.get(&effect).is_none_or(|old| chain.len() < old.len());

    if prefer {
        map.insert(effect, chain);
    }

    prefer
}

pub(super) fn chain(site: Site, rest: &[Site]) -> Vec<Site> {
    let mut result = vec![site];

    result.extend(rest.iter().copied().filter(|span| *span != site));

    if result.len() > MAX_CHAIN {
        // Preserve both ends, truncating only the middle of a long inferred chain.
        let tail = result.split_off(result.len() - 3);

        result.truncate(3);
        result.push(Site::Cut);
        result.extend(tail);
    }

    result
}
