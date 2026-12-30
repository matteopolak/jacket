//! Retained worker borrows are independent of the caller's remaining uses.
use super::super::tasks::Op as Task;
use super::diagnostics::Proof;
use super::{LIVE, Op, Origin, Reports};
use crate::rules::finding;

pub(super) fn emit(proof: Proof<'_>, out: &mut Reports) {
    let strict = proof.cx.lifetime_mode == jacket_config::LifetimeMode::Strict;
    let sweep = proof.sweep;
    let blocks = &proof.model.built.blocks;

    for i in proof.states.swept() {
        let block = &blocks[i];
        let state = proof.states.visited(i).unwrap();
        let at = match &block.op {
            // The worker first reads already-released memory when it is started.
            Op::Task(Task::Start {
                cells,
                possible,
                span,
                ..
            }) => {
                if (!possible || strict)
                    && cells.iter().any(|&c| {
                        sweep
                            .at(c)
                            .is_some_and(|c| super::super::dead(proof.cx, state[c]))
                    })
                {
                    let mut f = finding(
                        *span,
                        "this starts a borrower with storage whose lifetime has already ended"
                            .into(),
                        Some("start and finish the borrower before releasing its storage".into()),
                    );

                    f.secondary
                        .push((proof.origin, "borrowed storage originated here".into()));
                    out.use_after_free.push(f);
                }

                continue;
            }
            Op::End(end) if sweep.ends(end, state).is_some() => end.span,
            Op::Exit if matches!(proof.kind, Origin::Stack(_)) => proof.body.syntax.header.span,
            _ => continue,
        };

        for (&token, &slot) in &sweep.tokens {
            if if strict {
                state[slot] & LIVE == 0
            } else {
                state[slot] != LIVE
            } {
                continue;
            }

            let start = blocks
                .iter()
                .enumerate()
                .filter_map(|(j, b)| {
                    if let Op::Task(Task::Start {
                        token: t,
                        span,
                        ..
                    }) = b.op
                        && t == token
                        && proof.states.get(j).is_some()
                    {
                        Some((j, span))
                    } else {
                        None
                    }
                })
                .filter_map(|(j, span)| {
                    super::retained_witness::path(proof.model, j, i, token).map(|path| (span, path))
                })
                .min_by_key(|(_, (_, _, distance))| *distance);
            let flagged = strict && state[slot] != LIVE;
            let mut f = finding(
                block.site.filter(|s| s.file == proof.cx.file).unwrap_or(at),
                format!(
                    "{}storage ends while a started borrower may still {}",
                    if flagged {
                        "strict mode: "
                    } else {
                        ""
                    },
                    if token.header {
                        "retain its receiver"
                    } else {
                        "access it"
                    }
                ),
                Some(
                    if token.header {
                        "keep the receiver alive until borrower deinitialization"
                    } else {
                        "wait for successful borrower completion before releasing captured storage"
                    }
                    .into(),
                ),
            );

            f.strict = flagged;
            f.secondary
                .push((proof.origin, "borrowed storage originated here".into()));

            if let Some((start, (decisions, count, _))) = start {
                f.secondary.push((
                    start,
                    "borrower started here; no completion on this path".into(),
                ));

                if strict {
                    f.message.push_str(&format!(
                        "; shortest retained-borrow path shown ({count} from this start)"
                    ));

                    for (span, taken) in decisions {
                        f.secondary
                            .push((span, format!("bad path takes this condition as {taken}")));
                    }
                }
            }

            match proof.kind {
                Origin::Stack(_) | Origin::Statement(_) => out.returned_local_address.push(f),
                Origin::Temporary => out.temp_storage_escape.push(f),
                _ => out.use_after_free.push(f),
            }

            break;
        }
    }
}
