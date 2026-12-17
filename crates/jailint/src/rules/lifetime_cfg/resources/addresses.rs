//! Exposure proofs use typed argument addresses, preserving distinct offset-zero fields.
use super::{
    Cx, EffectKind, Event, HashSet, LifetimeBody, LifetimeOperand, Places, Prepared, Resolver,
    Root, Summaries,
};
use crate::rules::lifetime_summary::Seen;

pub(super) fn exposed(
    cx: &Cx,
    body: &LifetimeBody,
    prepared: &Prepared<'_>,
    summaries: &Summaries,
    places: &mut Places,
) -> HashSet<usize> {
    let mut safe_addresses = HashSet::default();

    for e in body.blocks.iter().flat_map(|b| &b.events) {
        if let Event::Call {
            callee,
            args,
            ..
        } = e
            && let Some(summary) = summaries.procs.get(callee)
        {
            for arg in args {
                if !summary.unknown_write.contains(&arg.formal)
                    && !summary.escapes.contains(&arg.formal)
                    && summary.guaranteed.keys().any(|e| {
                        e.kind == EffectKind::Free && e.target.root == Root::Parameter(arg.formal)
                    })
                    && let LifetimeOperand::Value(value) = arg.operand
                {
                    safe_addresses.insert((value, arg.span));
                }
            }
        }
    }

    for event in body.blocks.iter().flat_map(|b| &b.events) {
        if let Event::IndirectCall {
            callee,
            args,
            allocator: false,
            ..
        } = event
        {
            let targets = summaries.targets.get(body.procedure, *callee);

            for arg in args {
                if (!targets.unknown || cx.lifetime_mode == jacket_config::LifetimeMode::Strict)
                    && let LifetimeOperand::Value(v) = arg.operand
                {
                    safe_addresses.insert((v, arg.span));
                }
            }
        }

        if cx.lifetime_mode == jacket_config::LifetimeMode::Strict
            && let Event::Call {
                args, ..
            } = event
        {
            for arg in args {
                if let LifetimeOperand::Value(v) = arg.operand {
                    safe_addresses.insert((v, arg.span));
                }
            }
        }
    }

    let scoped_stores: Vec<_> = body
        .blocks
        .iter()
        .flat_map(|b| &b.events)
        .filter_map(|event| {
            let Event::Store {
                place,
                value,
                span,
                ..
            } = *event
            else {
                return None;
            };

            body.globals
                .iter()
                .any(|(v, global)| {
                    *v == place && summaries.targets.scoped_pointers.contains(global)
                })
                .then_some((value, span))
        })
        .collect();

    for event in body.blocks.iter().flat_map(|b| &b.events) {
        if let Event::Address {
            place,
            span,
            ..
        } = *event
            && scoped_stores.iter().any(|(value, store)| {
                place == *value
                    && store.file == span.file
                    && store.start <= span.start
                    && span.end <= store.end
            })
        {
            safe_addresses.insert((place, span));
        }
    }

    let mut read_only_addresses = HashSet::default();
    let mut uncertain_addresses = HashSet::default();
    let mut resolver = Resolver::for_prepared(cx.compiler, body, prepared, summaries);

    for event in body.blocks.iter().flat_map(|b| &b.events) {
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
            let LifetimeOperand::Value(v) = arg.operand else {
                continue;
            };
            let preserved = !targets.unknown
                && targets.procedures.iter().all(|p| {
                    summaries
                        .procs
                        .get(p)
                        .is_some_and(|s| s.preserves_address(arg.formal))
                        && !foreign_handle_slot(cx.compiler, *p, arg.formal)
                });
            let mut origins = Vec::new();

            origins.extend(resolver.object(arg));
            origins.extend(resolver.stored_address(v, &mut Seen::default()));

            for p in origins {
                let p = places.import(&resolver.places, p);

                if preserved {
                    read_only_addresses.insert(p);
                } else {
                    uncertain_addresses.insert(p);
                }
            }
        }
    }

    body.blocks
        .iter()
        .flat_map(|b| &b.events)
        .filter_map(|e| match e {
            Event::Address {
                place,
                ty,
                span,
            } if !safe_addresses.contains(&(*place, *span)) => {
                let p = places.place(*place, *ty);
                (!read_only_addresses.contains(&p) || uncertain_addresses.contains(&p)).then_some(p)
            }
            _ => None,
        })
        .collect()
}

/// A bodiless foreign procedure's pointer parameter to a handle-sized slot (`*HKEY`, `*s32`): the callee may
/// store a new handle through it, so a variable passed by address there takes a new value. The argument the
/// procedure releases is not a slot.
fn foreign_handle_slot(
    compiler: &jaic::sema::Compiler,
    proc: jaic::sema::ProcId,
    formal: usize,
) -> bool {
    let p = &compiler.pr.procs[proc.0 as usize];

    if p.lit.has_body() || !matches!(p.target, Some(jaic::sema::procs::ProcTarget::Foreign(_))) {
        return false;
    }

    let released = crate::rules::lifetime_movement::released_formal(compiler, proc)
        .or_else(|| crate::rules::lifetime_movement::maybe_released_formal(compiler, proc));
    let types = &compiler.ty.types;

    Some(formal) != released
        && p.sig
            .as_ref()
            .and_then(|sig| sig.params.get(formal))
            .is_some_and(|param| {
                !param.variadic
                    && types.pointee(param.ty).is_some_and(|pointee| {
                        types.is_pointer(pointee)
                            || types.int_info(pointee).is_some_and(|(bits, _)| bits > 8)
                    })
            })
}

/// Only the expansion root shares its caller lifetime; explicit nested blocks do not.
pub(super) fn storage_scope(
    body: &jaic::ide::lifetimes::LifetimeBody,
    mut scope: jaic::sema::ScopeId,
) -> jaic::sema::ScopeId {
    for _ in 0..64 {
        let Some((_, caller)) = body.macro_owners.iter().find(|(root, _)| *root == scope) else {
            break;
        };

        scope = *caller;
    }

    scope
}

// A dynamic element load can select a different allocation. Preserve a dead
// possibility for strict mode without promoting an unknown element to a must alias.
pub(super) fn loaded_state(model: &super::Model, source: usize, value: u8) -> u8 {
    if value & super::DEAD != 0
        && let super::Cell::Place(place) = model.cells.values[source]
        && model.places.paths[place].1.iter().any(|p| {
            matches!(
                p,
                crate::rules::lifetime_places::Projection::DynamicElement(_)
            )
        })
    {
        value | super::UNKNOWN
    } else {
        value
    }
}

pub(super) fn seed_state(op: &super::CfgOp) -> u8 {
    if matches!(
        op,
        super::CfgOp::Resource(super::Op::Seed {
            possible: true,
            ..
        })
    ) {
        super::LIVE | super::UNKNOWN
    } else {
        super::LIVE
    }
}


pub(super) fn define(state: &mut [u8], cell: Option<usize>) {
    if let Some(cell) = cell {
        state[cell] = super::UNKNOWN;
    }
}
