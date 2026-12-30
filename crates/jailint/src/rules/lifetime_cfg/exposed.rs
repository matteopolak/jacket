//! Which places other code can write behind the analysis' back: those whose address goes
//! anywhere but to a call whose writes through it are known.
use jaic::fxhash::HashSet;
use jaic::ide::lifetimes::{LifetimeEvent as Event, LifetimeOperand};
use jaic::sema::{Compiler, ProcId};

use super::{Cx, Places, Procedure, contains};
use crate::rules::lifetime_summary::{Resolver, Seen, Summaries};

pub(super) fn exposed<'a>(
    cx: &Cx<'a>,
    procedure: &Procedure<'a>,
    places: &mut Places,
) -> HashSet<usize> {
    let (body, summaries) = (procedure.body, procedure.summaries);
    let strict = cx.lifetime_mode == jacket_config::LifetimeMode::Strict;
    let events = || body.blocks.iter().flat_map(|b| &b.events);
    let mut resolver = Resolver::for_prepared(cx.compiler, body, procedure.prepared(cx), summaries);
    // The addresses passed to calls whose writes are known, as written and as the places they
    // turn out to be, and the places some other call can write.
    let mut lent = HashSet::default();
    let mut lent_places = HashSet::default();
    let mut open = HashSet::default();

    for event in events() {
        let (Event::Call {
            args,
            expands: false,
            ..
        }
        | Event::IndirectCall {
            args, ..
        }) = event
        else {
            continue;
        };
        let targets = resolver.call_targets(event);

        for arg in args {
            let LifetimeOperand::Value(value) = arg.operand else {
                continue;
            };
            let known = strict
                || !targets.unknown
                    && targets
                        .procedures
                        .iter()
                        .all(|&p| writes_known(cx.compiler, summaries, p, arg.formal));
            let found: Vec<_> = (resolver.object(arg).into_iter())
                .chain(resolver.stored_address(value, &mut Seen::default()))
                .map(|p| places.import(&resolver.places, p))
                .collect();

            if known {
                lent.insert((value, arg.span));
                lent_places.extend(found);
            } else {
                open.extend(found);
            }
        }
    }

    // A global that is bound to a local only while a call runs lets nothing else reach it.
    let bound: Vec<_> = events()
        .filter_map(|event| match *event {
            Event::Store {
                place,
                value,
                span,
                ..
            } => (body.globals.iter())
                .any(|(v, global)| {
                    *v == place && summaries.targets.scoped_pointers.contains(global)
                })
                .then_some((value, span)),
            _ => None,
        })
        .collect();

    events()
        .filter_map(|event| match *event {
            Event::Address {
                place,
                ty,
                span,
            } if !lent.contains(&(place, span))
                && !(bound.iter()).any(|&(v, store)| v == place && contains(store, span)) =>
            {
                let p = places.place(place, ty);

                (!lent_places.contains(&p) || open.contains(&p)).then_some(p)
            }
            _ => None,
        })
        .collect()
}

/// Whether the summary of `proc` says every write through the address passed as `formal`. One it
/// keeps is for the later call that writes through it to answer for.
fn writes_known(compiler: &Compiler, summaries: &Summaries, proc: ProcId, formal: usize) -> bool {
    (summaries.procs.get(&proc)).is_some_and(|s| {
        !s.unknown_write.contains(&formal)
            && (compiler.pr.procs[proc.0 as usize].lit.has_body()
                || compiler.proc_has_note(proc, "NoLifetimeEffects")
                || s.memory.is_some()
                || !s.may.is_empty()
                || !s.returns.is_empty())
    })
}
