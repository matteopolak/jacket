//! The messages of `#asm` diagnostics, as rendered: headline, snippet, notes and help.
//! Each case is a short program that triggers one code; x86-64 blocks name their CPU.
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
    cannot_take_lock: "asm-cannot-take-lock", Some(TargetCpu::X64), r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { lock_clflush [p]; } }";
    immediate: "asm-immediate", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.b x, 300; } }";
    mask_operand: "asm-mask-operand", None, r"main :: () { x: s64 = 1; y: s64 = 2; #asm AVX512F { k1: omr; kandw k1, x, y; } }";
    memory_operand_term: "asm-memory-operand-term", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q x, [1.5]; } }";
    no_instruction_form: "asm-no-instruction-form", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov?7 x, y; } }";
    operand_count: "asm-operand-count", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q x; } }";
    operand_form: "asm-operand-form", Some(TargetCpu::X64), r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { movzx x, y; } }";
    operand_must_variable_constant: "asm-operand-must-variable-constant", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q x, s64; } }";
    operand_type: "asm-operand-type", None, r"S :: struct { a: s64; b: s64; }
main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; s: S; #asm { add.q x, s; } }";
    register_argument_nested: "asm-register-argument-nested", None, r"c0 :: #code x; c1 :: #code c0; c2 :: #code c1; c3 :: #code c2; c4 :: #code c3; c5 :: #code c4; c6 :: #code c5; c7 :: #code c6; c8 :: #code c7; c9 :: #code c8; c10 :: #code c9;
main :: () { x: s64 = 1; #asm { mov.q x, c10; } }";
    registers: "asm-registers", Some(TargetCpu::X64), r"main :: () { a: u64 = 1; #asm { mul a, a, a; } }";
    scale_memory_operand: "asm-scale-memory-operand", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q x, [y + y*x]; } }";
    simd_register_operand: "asm-simd-register-operand", None, r"main :: () { r: __reg; }";
    size_suffix: "asm-size-suffix", None, r#"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov?"a" x, y; } }"#;
    target_mismatch: "asm-target-mismatch", Some(TargetCpu::Arm64), r#"#program_export "f" f :: () #c_call { #asm { pause; } } main :: () {}"#;
    unset_flag: "asm-unset-flag", Some(TargetCpu::X64), r"main :: () { x: s64 = 1; y: s64 = 2; #asm { adc x, y; } }";
    unknown_register_class: "asm-unknown-register-class", None, r"main :: () { x: s64 = 1; y: s64 = 2; p: *u8 = null; #asm { mov.q r: foo === a, x; } }";
}

/// An operand computed from a variable the block has already changed would read the old value.
#[test]
fn an_address_from_a_changed_variable() {
    for (name, body) in [
        (
            "asm-changed-index",
            "a := s64.[1, 2]; i := 0; y := 0; #asm { add.q i, 1; mov.q y, a[i]; }",
        ),
        (
            "asm-changed-pointer",
            "s: struct { x: s64; }; p := *s; y := 0; #asm { add.q p, 8; mov.q y, p.x; }",
        ),
        (
            "asm-changed-term",
            "a := s64.[1, 2]; k := s64.[0, 1]; i := 0; y := 0; #asm { inc.q i; mov.q y, [a.data + k[i]*8]; }",
        ),
    ] {
        check_named(
            name,
            "asm-operand-changed",
            &format!("main :: () {{ {body} }}"),
            Some(TargetCpu::X64),
        );
    }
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

/// An `#asm ARM64` block says what arm64 takes where an x86 habit writes something else.
#[test]
fn arm64_mistakes() {
    for (name, code, body) in [
        (
            "asm-arm64-q-size",
            "asm-no-instruction-form",
            "x := 1; #asm ARM64 { add.q x, x, x; }",
        ),
        (
            "asm-arm64-d-size",
            "asm-no-instruction-form",
            "x := 1; #asm ARM64 { add.d x, x, x; }",
        ),
        (
            "asm-arm64-arrangement",
            "asm-no-instruction-form",
            "#asm ARM64 { add.4s a:, b:, c:; fmla a, b, c; }",
        ),
        (
            "asm-arm64-x86-name",
            "asm-unsupported",
            "x := 1; #asm ARM64 { addps x, x; }",
        ),
        (
            "asm-arm64-flag",
            "asm-unset-flag",
            "x := 1; #asm ARM64 { adc x, x, x; }",
        ),
    ] {
        check_named(
            name,
            code,
            &format!("main :: () {{ {body} }}"),
            Some(TargetCpu::Arm64),
        );
    }

    check_named(
        "asm-arm64-on-x64",
        "asm-target-mismatch",
        "main :: () { x := 1; #asm ARM64 { add x, x, x; } }",
        Some(TargetCpu::X64),
    );
}
