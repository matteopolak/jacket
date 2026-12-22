//! Redraws the live line from a thread of its own.
use std::time::{Duration, Instant};

use super::{
    FILES, LIVE, Ordering, PHASE, PHASES, PROCEDURES, Phase, Status, activity, lock, write_err,
};

/// How often the line is redrawn, and how long it waits at the start (a fast build never shows
/// it).
const TICK: Duration = Duration::from_millis(80);

const FIRST_DRAW: Duration = Duration::from_millis(150);

pub(super) fn start() {
    let spawned = std::thread::Builder::new()
        .name("jaic-progress".into())
        .spawn(|| {
            std::thread::sleep(FIRST_DRAW);
            let mut frame = 0;

            loop {
                if !tick(&mut frame) {
                    return;
                }

                std::thread::sleep(TICK);
            }
        });

    if spawned.is_err() {
        LIVE.store(false, Ordering::Relaxed);
    }
}

/// One redraw. Returns whether to keep going.
fn tick(frame: &mut usize) -> bool {
    let mut term = lock();

    if term.done {
        return false;
    }

    let now = Instant::now();

    if term.hold_until.is_some_and(|until| now < until) || term.mid_line {
        return true;
    }

    let phase = PHASES
        .get(PHASE.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or(Phase::Checking);

    if phase == Phase::Program {
        return true;
    }

    let status = Status {
        phase,
        files: FILES.load(Ordering::Relaxed),
        procedures: PROCEDURES.load(Ordering::Relaxed),
    };
    let seconds = term
        .started
        .map_or(Duration::ZERO, |s| now - s)
        .as_secs_f64();
    let line = term
        .look
        .live(*frame, &activity(&status), seconds, term.warnings);

    *frame += 1;

    let mut out = String::new();

    // Rows that other output took down come back above the line.
    if term.printed < term.lines.len() {
        out.push_str(&term.clear());
        out.push_str(&term.print_rows());
    }

    out.push_str(&format!("\r{line}\x1b[K"));
    write_err(&out);
    term.drawn = true;
    true
}
