//! In a cross build a plain `#run` describes the target and `#run,host` the machine compiling,
//! whose results come back as values.
//!
//! Ours: how jaic targets, hosts and links platforms, and its native runtime
use jaic::sema::Options;
use jaic::shared::Shared;
use jaic::target::{TargetCpu, TargetOs};
use test_support::expect::{Program, Rejected};

const PRELUDE: &str = "Operating_System_Tag :: enum u32 { WINDOWS; LINUX; MACOS; WASM; } CPU_Tag :: enum u32 { X64; ARM64; CUSTOM; }";

/// `source` as `/main.jai`, beside the files a cross build of it may load, for this machine.
fn native<'a>(source: &str) -> Program<'a> {
    Program::at("/main.jai", source)
        .file(
            "/target_only.jai",
            "ONLY :: #run,host 6 * 7;\n#assert ONLY == 42;\n",
        )
        .file("/prelude/module.jai", PRELUDE)
        .file(
            "/modules/Probe/module.jai",
            "IS_HOST :: OS==BUILD_OS && CPU==BUILD_CPU;",
        )
        .options(|options| {
            options.preload = Some("/prelude/module.jai".into());
            options.import_paths = vec!["/modules".into()];
        })
}

/// [`native`] for another OS and CPU than the host's.
fn cross<'a>(source: &str) -> Program<'a> {
    let host = Options::host();
    let os = if host.os == TargetOs::Linux {
        TargetOs::Windows
    } else {
        TargetOs::Linux
    };
    let cpu = if host.cpu == TargetCpu::X64 {
        TargetCpu::Arm64
    } else {
        TargetCpu::X64
    };

    native(source).target(os, cpu)
}

#[test]
fn cross_target_host_constants_are_independent_of_target_constants() {
    cross("HOST :: #run,host -> bool {return OS==BUILD_OS && CPU==BUILD_CPU;}; #assert HOST; #assert OS!=BUILD_OS; main :: () {}").compiles();
}

#[test]
fn a_plain_run_describes_the_target() {
    let source = "\
        TARGET :: #run -> bool { return OS != BUILD_OS && CPU != BUILD_CPU; };\n\
        SAME :: #run OS;\n\
        #assert TARGET; #assert SAME == OS; #assert OS != #run,host OS;\n\
        main :: () {}";

    cross(source).compiles();
}

#[test]
fn a_host_run_works_in_a_file_only_the_target_loads() {
    cross("#if OS != BUILD_OS { #load \"target_only.jai\"; }\nmain :: () {}").compiles();
}

#[test]
fn a_host_run_has_the_hosts_imports() {
    cross("ANSWER :: #run,host -> int {return 6*7;}; TEXT :: #run,host -> string {return \"host value\";}; #assert ANSWER==42; #assert TEXT==\"host value\"; main :: () {}").compiles();
    cross("Target :: #import \"Probe\"; HOST :: #run,host -> bool {Local :: #import \"Probe\"; return Local.IS_HOST;} #assert HOST; #assert !Target.IS_HOST; main :: () {}").compiles();
}

#[test]
fn primitive_arrays_transfer_backing_storage_to_the_target() {
    cross("FIXED :: #run,host -> [3]int {return .[5,8,13];}; VIEW :: #run,host -> []int {v:[3]int=.[2,3,7];return v;} #assert FIXED[2]==13; #assert VIEW.count==3 && VIEW[0]==2 && VIEW[2]==7; main :: () {}").compiles();
}

#[test]
fn host_result_lists_keep_every_primitive_value_at_both_binding_sites() {
    cross("N, OK :: #run,host -> int, bool {return 23, OS==BUILD_OS;} #assert N==23 && OK; exercise :: ()->int {n,ok:=#run,host -> int,bool {return 31, CPU==BUILD_CPU;} if !ok return -1; return n;} #assert exercise()==31; main :: () {}").compiles();
}

/// `source`, cross-compiled, is rejected because its `#run,host` cannot run.
fn refused(source: &str) -> Rejected {
    let rejected = cross(source).rejected();

    rejected.says("`#run,host` cannot run here");
    rejected
}

#[test]
fn a_host_run_naming_a_local_constant_says_so() {
    // The twin sees only the file's `x`; the procedure's own `x` is what the run means.
    refused("x :: 5; f :: () { x :: 6; y :: #run,host x; #assert y == 6; } main :: () { f(); }")
        .says("a local of the procedure around it");
}

#[test]
fn a_host_run_naming_what_only_the_target_declares_says_so() {
    // The program as compiled for this machine has no `only`.
    cross("#if OS != BUILD_OS { only :: 17; } f :: () { y :: #run,host only; #assert y == 17; } main :: () { f(); }")
        .rejected()
        .says("unknown identifier `only`");
}

#[test]
fn a_host_run_that_makes_code_says_so() {
    refused("x :: 5; f :: () { c :: #run,host #code x; #insert c; } main :: () { f(); }")
        .says("#code");
}

#[test]
fn a_host_run_in_a_program_that_does_not_load_on_the_host_says_why() {
    // `OS == BUILD_OS` holds only in the host compiler, so only the twin fails to load.
    refused("#if OS == BUILD_OS { #import \"Not_There\"; }\nX :: #run,host 6 * 7;\nmain :: () {}")
        .says("Not_There");
}

#[test]
fn host_evaluation_shares_the_execution_budget() {
    // Isolated execution must not evade the caller's budget.
    cross("#run,host {while true {}} main :: () {}")
        .setup(|compiler| compiler.ct.interp.step_budget = Some(10))
        .rejected()
        .says("execution budget exhausted");
}

#[test]
fn host_effects_are_not_replayed_after_an_unresolved_target_body() {
    struct Observer(Shared<usize>);

    impl jaic::interp::Host for Observer {
        fn native_linking(&self) -> bool {
            false
        }

        fn isolated_host(&self) -> Option<Box<dyn jaic::interp::Host>> {
            Some(Box::new(Self(self.0.clone())))
        }

        fn write(&mut self, _: &[u8], _: bool) {
            panic!("unexpected write");
        }

        fn stand_in(&mut self, _: &str) -> Option<jaic::interp::StandIn> {
            None
        }

        fn foreign(
            &mut self,
            call: jaic::interp::ForeignCall<'_>,
            _: &[u64],
            _: &jaic::ir::Sig,
        ) -> Option<Result<Vec<u64>, String>> {
            if call.symbol != "observe_host" {
                return None;
            }

            self.0.set(self.0.get() + 1);
            Some(Ok(vec![1]))
        }
    }

    let effects = Shared::new(0);
    let counter = effects.clone();
    let rejected = cross("#placeholder Body; generator :: () { value := #run,host -> int { L :: #library \"observer\"; observe_host :: ()->int #foreign L; return observe_host(); } #insert Body; } #run generator(); main :: () {}")
        .setup(move |compiler| {
            compiler.ct.interp =
                jaic::interp::Interp::new(Box::new(Observer(counter)), jaic::layout::DataLayout::host());
        })
        .rejected();
    let error = rejected.text();

    // The unresolved body remains a real failure.
    assert!(
        error.contains("Body") || error.contains("placeholder"),
        "{error}"
    );
    assert_eq!(
        effects.get(),
        1,
        "executed host work must not be treated as an unstarted target attempt"
    );
}

#[test]
fn custom_provider_without_isolation_cannot_fall_back_to_native_execution() {
    struct RestrictedHost;

    impl jaic::interp::Host for RestrictedHost {
        fn native_linking(&self) -> bool {
            false
        }

        fn write(&mut self, _: &[u8], _: bool) {
            panic!("unexpected host write");
        }

        fn stand_in(&mut self, _: &str) -> Option<jaic::interp::StandIn> {
            None
        }

        fn foreign(
            &mut self,
            _: jaic::interp::ForeignCall<'_>,
            _: &[u64],
            _: &jaic::ir::Sig,
        ) -> Option<Result<Vec<u64>, String>> {
            panic!("unexpected foreign call");
        }
    }

    cross("#run,host {} main :: () {}")
        .setup(|compiler| {
            compiler.ct.interp = jaic::interp::Interp::new(
                Box::new(RestrictedHost),
                jaic::layout::DataLayout::host(),
            );
        })
        .rejected()
        .says("provides no host interpreter");
}

#[test]
fn non_cross_host_runs_keep_ordinary_lexical_behavior() {
    native("local :: 17; ANSWER :: #run,host -> int {return local;}; #assert ANSWER==17; main :: () {}").compiles();
}

#[test]
fn a_top_level_insert_run_runs_once_in_a_cross_build() {
    // The host twin runs it while it loads the program; the target reuses that result.
    let source = "make :: () -> string { return \"X :: 7;\"; } #insert #run make(); #assert X == 7; main :: () {}";
    let compiled = cross(source).compiles();
    let runs = compiled
        .compiler()
        .meta
        .perf
        .runs
        .iter()
        .filter(|run| run.outermost);

    assert_eq!(runs.count(), 1);
}

#[test]
fn a_host_run_ignores_libraries_only_the_target_has() {
    // The twin loads every import of the program, including a framework of the target's OS.
    // The interpreter answers `pthread_self` itself, so hosts without native calls run it too.
    let source = "\
        framework :: #library,system,link_always \"absent_target_framework_64\";\n\
        libc :: #library,system \"c\";\n\
        pthread_self :: () -> u64 #foreign libc;\n\
        #run,host pthread_self();\n\
        main :: () {}";

    cross(source).compiles();
}

#[test]
fn a_discarded_procedure_literal_run_compiles_in_a_cross_build() {
    // `#run () { ... }` without a call evaluates to the procedure and runs nothing.
    cross("#run () { x := 1; }; main :: () {}").compiles();
}

/// How many `#run`s the host twin ran when `source` compiled for another target.
fn twin_runs(source: &str) -> u64 {
    cross(source).compiles().compiler().meta.perf.twin_runs
}

#[test]
fn only_a_host_run_uses_the_twin() {
    assert_eq!(twin_runs("X :: #run 2 + 5; main :: () {}"), 0);
    assert_eq!(
        twin_runs(
            "x :: 5; f :: () { z := 1; y :: #run,host /* z */ x; #assert y == 5; } main :: () { f(); }"
        ),
        1
    );
}
