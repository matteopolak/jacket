//! Each top-level compile-time evaluation has a block budget of its own, and a host can stop
//! compile-time code altogether (an editor's wall-clock limit).
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::time::Duration;

use jaic::interp::{SandboxHost, SharedHost};
use jaic::shared::Shared;
use test_support::expect::Program;

const PRELUDE: &str = "Operating_System_Tag :: enum u32 { WINDOWS; LINUX; MACOS; WASM; } CPU_Tag :: enum u32 { X64; ARM64; CUSTOM; }";

fn program<'a>(source: &str, limit: Option<u64>) -> Program<'a> {
    Program::at("/main.jai", source)
        .file("/prelude/module.jai", PRELUDE)
        .options(move |options| {
            options.preload = Some("/prelude/module.jai".into());
            options.eval_step_limit = limit;
        })
}

/// Eight runs of a thousand steps each.
const EIGHT_RUNS: &str = "
count :: (n: int) -> int { total := 0; for 0..n { total += it; } return total; }
#run count(1000); #run count(1000); #run count(1000); #run count(1000);
#run count(1000); #run count(1000); #run count(1000); #run count(1000);
main :: () {}
";

#[test]
fn every_evaluation_starts_with_its_own_budget() {
    // Together the runs spend more than the limit, but none of them does alone.
    program(EIGHT_RUNS, Some(2000)).compiles();
    // With one budget for the whole compile, as before, the later runs trap.
    program(EIGHT_RUNS, None)
        .setup(|c| c.ct.interp.step_budget = Some(2000))
        .rejected()
        .says("execution budget exhausted");
}

#[test]
fn a_runaway_run_fails_alone_and_says_where_it_was() {
    let source = "
spin :: () { while true {} }
outer :: () { spin(); }
#run outer();
main :: () {}
";
    let rejected = program(source, Some(1000)).rejected();

    rejected
        .says("execution budget exhausted (1000 steps)")
        .says("still running `spin` at")
        .says("called from `outer` at")
        .says("raise the compile-time evaluation budget")
        // The error is at the directive that started the run, not inside the loop.
        .at("#run outer();");
    assert_eq!(rejected.compiler().ct.interp.budget_traps, 1);
}

#[test]
fn runs_after_a_runaway_one_still_run() {
    // The runaway is first in the program; the constant after it is evaluated by its own budget.
    let source = "
spin :: () { while true {} }
Bad :: #run spin();
Good :: #run 1 + 2;
main :: () {}
";
    let rejected = program(source, Some(1000)).rejected();

    rejected.says("still running `spin`");
    let diagnostics = rejected.into_compiler().ide_check_all();
    let messages: Vec<_> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    let exhausted = messages
        .iter()
        .filter(|m| m.contains("execution budget exhausted"))
        .count();

    assert!(exhausted <= 1, "{messages:#?}");
}

#[test]
fn a_stopped_host_runs_no_compile_time_code() {
    let host = Shared::new(SandboxHost::default());

    host.borrow_mut().stop_after(Duration::ZERO);
    program(
        "count :: (n: int) -> int { total := 0; for 0..n { total += it; } return total; } #run count(3); main :: () {}",
        Some(1000),
    )
    .setup(|c| c.ct.interp.set_host(Box::new(SharedHost(host))))
    .rejected()
    .says("checking stopped");
}

#[test]
fn the_wall_clock_limit_interrupts_a_running_loop() {
    let host = Shared::new(SandboxHost::default());

    host.borrow_mut().stop_after(Duration::from_millis(100));
    let shared = host.clone();

    program("#run { while true {} } main :: () {}", None)
        .setup(|c| {
            c.ct.interp.step_budget = Some(u64::MAX);
            c.ct.interp.set_host(Box::new(SharedHost(shared)));
        })
        .rejected()
        .says("checking stopped")
        .never_says("budget");
    assert!(host.borrow_mut().has_stopped());
}
