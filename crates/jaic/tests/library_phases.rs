//! Required target libraries and embedding host services have separate phases.
//!
//! Ours: how jaic targets, hosts and links platforms, and its native runtime
use std::sync::Arc;

use jaic::shared::Shared;
use jaic::{
    interp::{Host, Interp},
    ir,
    sema::{Compiler, Options, ProgramSource, VirtualFs},
    target::{TargetCpu, TargetOs},
};

struct Observer {
    calls: Shared<usize>,
    value: Box<i64>,
}

impl Host for Observer {
    fn write(&mut self, _: &[u8], _: bool) {
    }

    fn native_linking(&self) -> bool {
        true
    }

    fn stand_in(&mut self, _: &str) -> Option<jaic::interp::StandIn> {
        None
    }

    fn foreign(
        &mut self,
        _: jaic::interp::ForeignCall<'_>,
        _: &[u64],
        _: &ir::Sig,
    ) -> Option<Result<Vec<u64>, String>> {
        None
    }

    fn foreign_data(&mut self, symbol: &str) -> Option<u64> {
        if symbol != "independent_embedding_data_603" {
            return None;
        }

        self.calls.set(self.calls.get() + 1);
        Some((&raw const *self.value) as u64)
    }
}

fn compiler(cross_os: bool, cross_cpu: bool) -> (Compiler, Shared<usize>) {
    let mut options = Options::host();

    options.runtime_support = false;

    let os = match options.os {
        os if !cross_os => os,
        TargetOs::Windows => TargetOs::Linux,
        _ => TargetOs::Windows,
    };
    let cpu = match options.cpu {
        cpu if !cross_cpu => cpu,
        TargetCpu::X64 => TargetCpu::Arm64,
        _ => TargetCpu::X64,
    };

    jaic::target::select_os_cpu(&mut options, Some(os), Some(cpu));

    let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));
    let calls = Shared::new(0);

    compiler.ct.interp = Interp::new(
        Box::new(Observer {
            calls: calls.clone(),
            value: Box::new(37),
        }),
        jaic::layout::DataLayout::host(),
    );
    (compiler, calls)
}

const REQUIREMENT: &str =
    "required :: #library,link_always \"independent_missing_target_requirement_603\";";

const HOST_CALL: &str = "independent_embedding_data_603: int #elsewhere; #assert independent_embedding_data_603==37; main :: () {}";

#[test]
fn cross_target_host_service_does_not_load_unrelated_target_requirements() {
    for (os, cpu) in [(true, false), (false, true), (true, true)] {
        let (mut c, calls) = compiler(os, cpu);
        let source = format!("{REQUIREMENT}{HOST_CALL}");

        if let Err(error) = c.compile_sources(&[ProgramSource::String(source)]) {
            panic!("{}", error.render(&c.src.sources));
        }

        assert_eq!(calls.get(), 1);
        assert!(c.out.program.cross_target);
        assert_eq!(c.out.program.libraries.len(), 1);
        assert!(c.out.program.libraries[0].link_always);
    }
}

#[test]
fn same_target_host_service_still_initializes_required_libraries() {
    let (mut c, calls) = compiler(false, false);
    let error = c
        .compile_sources(&[ProgramSource::String(format!("{REQUIREMENT}{HOST_CALL}"))])
        .expect_err("missing required library must fail");

    assert!(
        error.message.contains("required native library"),
        "{}",
        error.render(&c.src.sources)
    );
    assert_eq!(calls.get(), 0);
}

#[test]
fn runtime_requirement_is_not_removed_from_cross_target_program() {
    let (mut c, _) = compiler(true, true);

    c.compile_sources(&[ProgramSource::String(format!(
        "{REQUIREMENT}main :: () {{}}"
    ))])
    .unwrap();
    c.ct.interp.compile_time = false;
    let error =
        c.ct.interp
            .call(&c.out.program, ir::FuncId(0), &[])
            .expect_err("runtime required library remains mandatory");

    assert!(
        error.message.contains("required native library"),
        "{}",
        error.message
    );
}

#[test]
fn explicit_unavailable_target_foreign_is_still_rejected() {
    let (mut c, calls) = compiler(true, true);
    let source = format!(
        "{REQUIREMENT}target_call :: () -> int #foreign required \"independent_absent_target_symbol_603\"; #assert target_call()==1; main :: () {{}}"
    );
    let error = c
        .compile_sources(&[ProgramSource::String(source)])
        .expect_err("an actual unavailable target call must fail");

    assert!(
        error.message.contains("foreign procedure") && error.message.contains("not available"),
        "{}",
        error.render(&c.src.sources)
    );
    assert_eq!(calls.get(), 0);
}

const STATIC_REQUIREMENT: &str =
    "static_only :: #library,link_always,no_dll \"independent_static_only_requirement_64\";";

#[test]
fn static_only_requirement_is_not_loaded_at_compile_time() {
    let (mut c, calls) = compiler(false, false);

    if let Err(error) = c.compile_sources(&[ProgramSource::String(format!(
        "{STATIC_REQUIREMENT}{HOST_CALL}"
    ))]) {
        panic!("{}", error.render(&c.src.sources));
    }

    assert_eq!(calls.get(), 1);
    assert!(c.out.program.libraries[0].no_dll);
}

#[test]
fn compile_time_call_into_static_only_library_names_the_library() {
    let (mut c, _) = compiler(false, false);
    let source = format!(
        "{STATIC_REQUIREMENT}static_call :: () -> int #foreign static_only \"independent_static_symbol_64\"; #assert static_call()==1; main :: () {{}}"
    );
    let error = c
        .compile_sources(&[ProgramSource::String(source)])
        .expect_err("a static-only library cannot be called while compiling");

    assert!(
        error.message.contains("has no dynamic library (`,no_dll`)"),
        "{}",
        error.render(&c.src.sources)
    );
}
