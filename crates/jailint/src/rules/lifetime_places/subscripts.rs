//! Which subscripts read a local variable that only visible writes can change.
use jaic::fxhash::{HashMap, HashSet};
use jaic::ide::lifetimes::{LifetimeBody, LifetimeEvent as Event};
use jaic::ir::Val;

/// Each value loaded or copied from a local whose address is never taken, with that local.
pub(super) fn variables(body: &LifetimeBody, events: &[&Event]) -> HashMap<Val, Val> {
    let local: HashSet<Val> = body.stack_places.iter().copied().collect();
    let exposed: HashSet<Val> = events
        .iter()
        .filter_map(|event| match **event {
            Event::Address {
                place, ..
            } => Some(place),
            _ => None,
        })
        .collect();
    let mut variables = HashMap::default();

    for event in events {
        match **event {
            Event::Load {
                place,
                value,
                ..
            } if local.contains(&place) && !exposed.contains(&place) => {
                variables.insert(value, place);
            }
            Event::Copy {
                value,
                source,
            } => {
                if let Some(&place) = variables.get(&source) {
                    variables.insert(value, place);
                }
            }
            _ => {}
        }
    }

    variables
}
