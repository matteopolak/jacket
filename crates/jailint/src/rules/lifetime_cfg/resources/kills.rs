//! Which operations release what a candidate follows.
use super::{Cx, DEAD, LIVE, Op, Origin, contains, inside};

/// Whether `op` ends the life of a value of `origin`.
pub(super) fn kills(
    cx: &Cx,
    op: &Op,
    origin: Origin,
    region: Option<usize>,
    state: &[u8],
    index: &impl Fn(usize) -> Option<usize>,
) -> bool {
    match op {
        Op::MayFree {
            cell, ..
        } => {
            cx.lifetime_mode == jacket_config::LifetimeMode::Strict
                && !matches!(origin, Origin::Stack(_) | Origin::Statement(_))
                && index(*cell).is_some_and(|c| state[c] & LIVE != 0)
        }
        Op::MayRegion {
            region: r,
            cells,
            ..
        } => {
            cx.lifetime_mode == jacket_config::LifetimeMode::Strict
                && !matches!(origin, Origin::Stack(_) | Origin::Statement(_))
                && (region == Some(*r)
                    || cells
                        .iter()
                        .any(|c| index(*c).is_some_and(|n| state[n] & LIVE != 0)))
        }
        Op::MayReset(_) => {
            cx.lifetime_mode == jacket_config::LifetimeMode::Strict
                && matches!(origin, Origin::Temporary)
        }
        Op::MayRestore(cell, _) => {
            cx.lifetime_mode == jacket_config::LifetimeMode::Strict
                && matches!(origin, Origin::Temporary)
                && index(*cell).is_some_and(|c| state[c + (state.len() - 1) / 2] & DEAD != 0)
        }
        Op::Advance(p, _) | Op::MayAdvance(p, _) => matches!(origin, Origin::Until(id) if id == *p),
        Op::Free {
            cell,
            data,
            ..
        } => {
            !matches!(origin, Origin::Stack(_) | Origin::Statement(_))
                && (!data || matches!(origin, Origin::Released))
                && index(*cell).is_some_and(|c| {
                    if cx.lifetime_mode == jacket_config::LifetimeMode::Strict {
                        state[c] & LIVE != 0
                    } else {
                        state[c] == LIVE
                    }
                })
        }
        Op::FreeRegion {
            region: r,
            cell,
            ..
        } => {
            region == Some(*r)
                || index(*cell).is_some_and(|c| {
                    if cx.lifetime_mode == jacket_config::LifetimeMode::Strict {
                        state[c] & LIVE != 0
                    } else {
                        state[c] == LIVE
                    }
                })
        }
        Op::Reset(_) => matches!(origin, Origin::Temporary),
        Op::Restore(cell, _) => {
            matches!(origin, Origin::Temporary)
                && index(*cell).is_some_and(|c| state[c + (state.len() - 1) / 2] == DEAD)
        }
        Op::ScopeEnd(parent, _) => {
            matches!(origin, Origin::Stack(child) if inside(cx, child, *parent))
        }
        Op::StatementEnd(span) => matches!(origin, Origin::Statement(at) if contains(*span, at)),
        _ => false,
    }
}
