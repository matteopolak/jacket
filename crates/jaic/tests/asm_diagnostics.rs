//! The messages of `#asm` diagnostics, as rendered: headline, snippet, notes and help.
//! Each case is a short program that triggers one code; x86-64-only instructions name their CPU.
//!
//! Ours: how jaic words, codes and hints its diagnostics
use jaic::target::TargetCpu;

/// The rendered error of `source` for `cpu` on Linux, or for the host when `None`: a target names its OS, so the text does not depend on the machine running the test.
fn rendered(source: &str, cpu: Option<TargetCpu>) -> String {
    let stdlib = test_support::repo::stdlib();
    let mut options = jaic::sema::Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&jaic::sema::NativeFs, &stdlib);

    if let Some(cpu) = cpu {
        jaic::target::select_os_cpu(&mut options, Some(jaic::target::TargetOs::Linux), Some(cpu));
    }

    let mut compiler =
        jaic::sema::Compiler::new(options, std::sync::Arc::new(jaic::sema::NativeFs));

    match compiler.compile_sources(&[jaic::sema::ProgramSource::String(source.into())]) {
        Ok(()) => panic!("expected an error in:\n{source}"),
        Err(error) => error.render(&compiler.src.sources).replace('\\', "/"),
    }
}

/// Snapshot the message `source` gives, which must carry `code`.
fn check(code: &str, source: &str, cpu: Option<TargetCpu>) {
    check_named(code, code, source, cpu);
}

/// `check`, with the snapshot kept under `name`.
fn check_named(name: &str, code: &str, source: &str, cpu: Option<TargetCpu>) {
    let text = rendered(source, cpu);

    assert!(text.contains(&format!("error[{code}]")), "{text}");
    test_support::assert_snapshot!(name, text);
}

macro_rules! cases {
    ($($name:ident: $code:literal, $cpu:expr, $source:expr;)*) => {
        $(
            #[test]
            fn $name() {
                check($code, $source, $cpu);
            }
        )*
    };
}

cases! {
    cache_operation: "asm-cache-operation", Some(TargetCpu::X64), r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { clflush [p]; } }";
    cannot_take_lock: "asm-cannot-take-lock", Some(TargetCpu::X64), r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { lock_clflush [p]; } }";
    expected_general_purpose: "asm-expected-general-purpose", None, r"main :: () {
    f: float32 = 1;
    #asm SSE4_1 { a_: vec; pinsrd a_, f, 1; }
}";
    immediate: "asm-immediate", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.b x, 300; } }";
    invalid_operand_sizes: "asm-invalid-operand-sizes", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { movsxwb x, y; } }";
    lea_source: "asm-lea-source", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { lea.q x, y; } }";
    mask_operand: "asm-mask-operand", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm AVX512F { k1: kmask; kandw k1, x, y; } }";
    memory_operand_term: "asm-memory-operand-term", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q x, [1.5]; } }";
    needs_element_size: "asm-needs-element-size", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { movs x, y; } }";
    needs_source_destination: "asm-needs-source-destination", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { movzx x, y; } }";
    no_instruction_form: "asm-no-instruction-form", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov?7 x, y; } }";
    only_int_3: "asm-only-int-3", None, r"main :: () { #asm { int 5; } }";
    operand_count: "asm-operand-count", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q x; } }";
    operand_form: "asm-operand-form", Some(TargetCpu::X64), r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { stmxcsr x; } }";
    operand_must_variable_constant: "asm-operand-must-variable-constant", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q x, s64; } }";
    operand_type: "asm-operand-type", None, r"S :: struct { a: s64; b: s64; }
main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; s: S; #asm { add.q x, s; } }";
    register_argument_nested: "asm-register-argument-nested", None, r"c0 :: #code x; c1 :: #code c0; c2 :: #code c1; c3 :: #code c2; c4 :: #code c3; c5 :: #code c4; c6 :: #code c5; c7 :: #code c6; c8 :: #code c7; c9 :: #code c8; c10 :: #code c9;
main :: () { x: s64 = 1; #asm { mov.q x, c10; } }";
    register_size: "asm-register-size", Some(TargetCpu::X64), r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { rdrand.b x; } }";
    requires_x86_64: "asm-requires-x86-64", Some(TargetCpu::Arm64), r"main :: () { #asm { pause; } }";
    scale_memory_operand: "asm-scale-memory-operand", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q x, [y + y*x]; } }";
    simd_register_operand: "asm-simd-register-operand", None, r"main :: () { r: __reg; }";
    size_suffix: "asm-size-suffix", None, r#"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov?"a" x, y; } }"#;
    syscall_argument_operand: "asm-syscall-argument-operand", Some(TargetCpu::X64), r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { syscall t1:, t2:, y, x; } }";
    unknown_register_class: "asm-unknown-register-class", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q r: foo === a, x; } }";
}

/// `lock_` on an instruction that is not a read-modify-write one is refused.
#[test]
fn lock_on_an_instruction_that_cannot_take_it() {
    for (name, body) in [
        ("lock_mov", "lock_mov.q x, y;"),
        ("lock_shl", "lock_shl.q [p], x;"),
        ("lock_cmp", "lock_cmp.q [p], x;"),
        ("lock_bt", "lock_bt.q [p], x;"),
        ("lock_lea", "lock_lea.q x, [p];"),
    ] {
        let source =
            format!("main :: () {{ x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm {{ {body} }} }}");
        let text = rendered(&source, Some(TargetCpu::X64));

        assert!(
            text.contains("error[asm-cannot-take-lock]"),
            "{name}: {text}"
        );
    }

    check_named(
        "asm-cannot-take-lock-data-move",
        "asm-cannot-take-lock",
        "main :: () { x: s64 = 1; y: s64 = 2; #asm { lock_mov.q x, y; } }",
        Some(TargetCpu::X64),
    );
}
