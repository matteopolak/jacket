//! Isolated host evaluation transfers values, never target lexical bindings.
//!
//! Ours: how jaic targets, hosts and links platforms, and its native runtime
use std::path::Path;
use std::sync::Arc;

use jaic::sema::{Compiler, Options, VirtualFs};
use jaic::shared::Shared;
use jaic::target::{TargetCpu, TargetOs};

fn compile(source: &str, cross: bool) -> Result<(), String> {
    compile_configured(source, cross, |_| {})
}

fn compile_configured(
    source: &str,
    cross: bool,
    configure: impl FnOnce(&mut Compiler),
) -> Result<(), String> {
    let mut compiler = compiler_for(source, cross);

    configure(&mut compiler);
    compiler
        .compile_program(Path::new("/main.jai"))
        .map_err(|error| error.render(&compiler.src.sources))
}

/// A compiler for `/main.jai` holding `source`, for another OS and CPU than the host's when
/// `cross`.
fn compiler_for(source: &str, cross: bool) -> Compiler {
    let mut fs = VirtualFs::default();

    fs.insert("/main.jai", source.as_bytes());
    fs.insert("/prelude/module.jai", "Operating_System_Tag :: enum u32 { WINDOWS; LINUX; MACOS; WASM; } CPU_Tag :: enum u32 { X64; ARM64; CUSTOM; }".as_bytes());
    fs.insert(
        "/modules/Probe/module.jai",
        "IS_HOST :: OS==BUILD_OS && CPU==BUILD_CPU;".as_bytes(),
    );
    let mut options = Options::host();

    options.runtime_support = false;
    options.preload = Some("/prelude/module.jai".into());
    options.import_paths = vec!["/modules".into()];

    if cross {
        let os = if options.os == TargetOs::Linux {
            TargetOs::Windows
        } else {
            TargetOs::Linux
        };
        let cpu = if options.cpu == TargetCpu::X64 {
            TargetCpu::Arm64
        } else {
            TargetCpu::X64
        };

        jaic::target::select_os_cpu(&mut options, Some(os), Some(cpu));
    }

    Compiler::new(options, Arc::new(fs))
}

#[test]
fn cross_target_host_constants_are_independent_of_target_constants() {
    compile("HOST :: #run,host -> bool {return OS==BUILD_OS && CPU==BUILD_CPU;}; #assert HOST; #assert OS!=BUILD_OS; main :: () {}", true).unwrap();
}

#[test]
fn host_imports_are_resolved_in_the_isolated_procedure() {
    // No bootstrap or native functions are needed to establish host isolation.
    compile("ANSWER :: #run,host -> int {return 6*7;}; TEXT :: #run,host -> string {return \"host value\";}; #assert ANSWER==42; #assert TEXT==\"host value\"; main :: () {}", true).unwrap();
    compile("Target :: #import \"Probe\"; HOST :: #run,host -> bool {Local :: #import \"Probe\"; return Local.IS_HOST;} #assert HOST; #assert !Target.IS_HOST; main :: () {}", true).unwrap();
}

#[test]
fn primitive_arrays_transfer_backing_storage_to_the_target() {
    compile("FIXED :: #run,host -> [3]int {return .[5,8,13];}; VIEW :: #run,host -> []int {v:[3]int=.[2,3,7];return v;} #assert FIXED[2]==13; #assert VIEW.count==3 && VIEW[0]==2 && VIEW[2]==7; main :: () {}", true).unwrap();
}

#[test]
fn host_result_lists_keep_every_primitive_value_at_both_binding_sites() {
    compile("N, OK :: #run,host -> int, bool {return 23, OS==BUILD_OS;} #assert N==23 && OK; exercise :: ()->int {n,ok:=#run,host -> int,bool {return 31, CPU==BUILD_CPU;} if !ok return -1; return n;} #assert exercise()==31; main :: () {}",true).unwrap();
}

#[test]
fn host_procedure_cannot_have_even_defaulted_parameters() {
    let error = compile(
        "N :: #run,host (arg:int=3)->int {return arg;}(); main :: () {}",
        true,
    )
    .expect_err("host entry procedure must have no parameters");

    assert!(error.contains("must take no arguments"), "{error}");
}

#[test]
fn unsupported_host_result_domains_keep_explicit_diagnostics() {
    for source in [
        "N :: #run,host -> *int {return null;}; main :: () {}",
        "N :: #run,host -> Type {return int;}; main :: () {}",
    ] {
        let error =
            compile(source, true).expect_err("host pointers and types cannot escape isolation");

        assert!(error.contains("#run,host"), "{error}");
    }
}

#[test]
fn cross_target_host_run_rejects_target_capture() {
    let error = compile(
        "target_only :: 17; ANSWER :: #run,host -> int {return target_only;}; main :: () {}",
        true,
    )
    .expect_err("isolated host evaluation cannot capture target declarations");

    assert!(
        error.contains("unknown identifier") && error.contains("target_only"),
        "{error}"
    );
}

#[test]
fn host_evaluation_shares_the_execution_budget() {
    let error = compile_configured(
        "#run,host {while true {}} main :: () {}",
        true,
        |compiler| compiler.ct.interp.step_budget = Some(10),
    )
    .expect_err("isolated execution must not evade the caller's budget");

    assert!(error.contains("execution budget exhausted"), "{error}");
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

        fn foreign(
            &mut self,
            symbol: &str,
            _: &[u64],
            _: &jaic::ir::Sig,
        ) -> Option<Result<Vec<u64>, String>> {
            if symbol != "observe_host" {
                return None;
            }

            self.0.set(self.0.get() + 1);
            Some(Ok(vec![1]))
        }
    }

    let effects = Shared::new(0);
    let counter = effects.clone();
    let error=compile_configured("#placeholder Body; generator :: () { value := #run,host -> int { L :: #library \"observer\"; observe_host :: ()->int #foreign L; return observe_host(); } #insert Body; } #run generator(); main :: () {}",true,move |compiler|compiler.ct.interp=jaic::interp::Interp::new(Box::new(Observer(counter)), jaic::layout::DataLayout::host())).expect_err("unresolved body must remain a real failure");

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

        fn foreign(
            &mut self,
            _: &str,
            _: &[u64],
            _: &jaic::ir::Sig,
        ) -> Option<Result<Vec<u64>, String>> {
            panic!("unexpected foreign call");
        }
    }

    let error = compile_configured("#run,host {} main :: () {}", true, |compiler| {
        compiler.ct.interp =
            jaic::interp::Interp::new(Box::new(RestrictedHost), jaic::layout::DataLayout::host());
    })
    .expect_err("an unsupported isolation provider must be diagnosed");

    assert!(
        error.contains("does not provide isolated #run,host"),
        "{error}"
    );
}

#[test]
fn non_cross_host_runs_keep_ordinary_lexical_behavior() {
    compile("local :: 17; ANSWER :: #run,host -> int {return local;}; #assert ANSWER==17; main :: () {}", false).unwrap();
}

#[test]
fn a_top_level_insert_run_runs_once_in_a_cross_build() {
    // The host twin runs it while it loads the program; the target reuses that result.
    let source = "make :: () -> string { return \"X :: 7;\"; } #insert #run make(); #assert X == 7; main :: () {}";
    let mut compiler = compiler_for(source, true);

    if let Err(error) = compiler.compile_program(Path::new("/main.jai")) {
        panic!("{}", error.render(&compiler.src.sources));
    }

    let runs = compiler.meta.perf.runs.iter().filter(|run| run.outermost);

    assert_eq!(runs.count(), 1);
}

#[test]
fn a_plain_run_in_a_cross_build_ignores_libraries_only_the_target_has() {
    // The twin loads every import of the program, including a framework of the target's OS.
    let source = "\
        framework :: #library,system,link_always \"absent_target_framework_64\";\n\
        libc :: #library,system \"c\";\n\
        malloc :: (size: u64) -> *void #foreign libc;\n\
        #run malloc(8);\n\
        main :: () {}";

    if let Err(error) = compile(source, true) {
        panic!("{error}");
    }
}

#[test]
fn a_discarded_procedure_literal_run_compiles_in_a_cross_build() {
    // `#run () { ... }` without a call evaluates to the procedure and runs nothing.
    compile("#run () { x := 1; }; main :: () {}", true).unwrap();
}

#[test]
fn a_host_twin_that_cannot_be_made_is_reported_as_a_warning() {
    // `OS == BUILD_OS` holds only in the host compiler, so only the twin fails to load.
    let mut compiler = compiler_for(
        "#if OS == BUILD_OS { #import \"Not_There\"; }\nX :: #run 6 * 7;\n#assert X == 42;\nmain :: () {}",
        true,
    );

    compiler.compile_program(Path::new("/main.jai")).unwrap();

    let warnings: Vec<_> = compiler
        .diag
        .warnings
        .iter()
        .filter(|w| w.code == jaic::diagnostics::Code::HostTwinUnavailable)
        .collect();

    assert_eq!(warnings.len(), 1, "{:?}", compiler.diag.warnings);
    assert!(
        warnings[0].message.contains("Not_There"),
        "{}",
        warnings[0].message
    );
}

/// How many `#run`s the host twin ran when `source` compiled for another target.
fn twin_runs(source: &str) -> u64 {
    let mut compiler = compiler_for(source, true);

    if let Err(error) = compiler.compile_program(Path::new("/main.jai")) {
        panic!("{}", error.render(&compiler.src.sources));
    }

    compiler.meta.perf.twin_runs
}

#[test]
fn a_name_in_a_comment_does_not_keep_a_run_off_the_twin() {
    let source = "\
        f :: () -> int { x := 1; y :: #run /* x */ 2 + 5; return y + x; }\n\
        main :: () { f(); }";

    assert_eq!(twin_runs(source), 1);
}

#[test]
fn a_run_naming_a_local_constant_stays_on_the_target() {
    // The twin sees only the file's `x`; the procedure's own `x` is what the run means.
    let source = "\
        x :: 5;\n\
        f :: () { x :: 6; y :: #run x; #assert y == 6; }\n\
        main :: () { f(); }";

    assert_eq!(twin_runs(source), 0);
}

#[test]
fn a_run_naming_only_the_files_names_runs_on_the_twin() {
    let source = "\
        x :: 5;\n\
        f :: () { z := 1; y :: #run x; #assert y == 5; }\n\
        main :: () { f(); }";

    assert_eq!(twin_runs(source), 1);
}

#[test]
fn a_run_that_makes_code_stays_on_the_target() {
    let source = "\
        x :: 5;\n\
        f :: () { c :: #run #code x; }\n\
        main :: () { f(); }";

    assert_eq!(twin_runs(source), 0);
}
