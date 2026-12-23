//! jaic's `-O2` pass list: LLVM's `default<O2>` without the passes that cost compile time and gain
//! nothing on the benchmarks, with the loop unroller that matters kept.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic_llvm::{OptLevel, emit_object};
use test_support::{TempDir, process::checked, toolchain};

/// The passes `o2.pipeline` leaves out of LLVM's `default<O2>` (its header names the same ones).
const DROPPED: &[&str] = &[
    "mldst-motion",
    "loop-unroll-full",
    "loop-interchange",
    "loop-distribute",
    "loop-sink",
    "mergeicmps",
    "expand-memcmp",
    "dfa-jump-threading",
    "libcalls-shrinkwrap",
    "openmp-opt",
    "openmp-opt-cgscc",
    "coro-early",
    "coro-split",
    "coro-elide",
    "coro-cleanup",
    "coro-annotation-elide",
    "memprof-remove-attributes",
    "annotation2metadata",
    "ee-instrument",
    "cg-profile",
    "alloc-token",
    "transform-warning",
    "lower-comment-string",
    "annotation-remarks",
];

/// The name of a pass element: what comes before its `<options>` or `(children)`.
fn pass_name(element: &str) -> &str {
    element
        .find(['<', '('])
        .map_or(element, |end| &element[..end])
}

/// Splits `list` at the commas outside every `<>` and `()`.
fn split_top_level(list: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0;

    for (at, c) in list.char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' | ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&list[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }

    parts.push(&list[start..]);
    parts
}

/// `list` without the passes in [`DROPPED`], however deep they sit in the pass managers.
fn without_dropped(list: &str) -> String {
    let mut kept = Vec::new();

    for element in split_top_level(list) {
        if DROPPED.contains(&pass_name(element)) {
            continue;
        }

        match element.find('(') {
            Some(open) if element.ends_with(')') => {
                let inner = &element[open + 1..element.len() - 1];
                let rest = without_dropped(inner);

                // A manager whose passes were all dropped goes too.
                if rest.is_empty() && !inner.is_empty() {
                    continue;
                }

                kept.push(format!("{}({rest})", &element[..open]));
            }
            _ => kept.push(element.to_string()),
        }
    }

    kept.join(",")
}

#[test]
fn the_o2_list_leaves_out_the_passes_that_do_not_pay() {
    let list = OptLevel::O2.pipeline().unwrap();

    for pass in [
        "mldst-motion",
        "loop-unroll-full",
        "openmp-opt",
        "coro-early",
        "ee-instrument",
        "cg-profile",
    ] {
        assert!(!list.contains(pass), "`{pass}` is in the -O2 list");
    }

    // The one unroller left unrolls fixed-count loops and shortens the others.
    assert!(list.contains("loop-unroll<O2>"));
    assert!(list.contains("loop-vectorize"));
    assert!(list.contains("gvn<>"));
}

#[test]
fn the_o2_list_runs_and_still_unrolls_a_fixed_count_loop() {
    let mut options = Options::host();

    options.runtime_support = false;
    let mut c = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(e) = c.compile_sources(&[ProgramSource::String(
        "main :: () {}\n#program_export \"sum4\"\nsum4 :: (p: *s64) -> s64 #c_call {\n    total: s64;\n    for 0..3 total += p[it];\n    return total;\n}\n".into(),
    )]) {
        panic!("{}", e.render(&c.src.sources));
    }

    let dir = TempDir::new("o2-pipeline");
    let ir = dir.join("after.ll");

    emit_object(
        &mut c.out.program,
        &jaic_llvm::Options {
            opt_level: OptLevel::O2,
            codegen: jaic_llvm::Codegen {
                ir_after: Some(ir.clone()),
                ..Default::default()
            },
            ..Default::default()
        },
        &dir.join("o2.o"),
    )
    .unwrap();

    let text = std::fs::read_to_string(&ir).unwrap();

    assert!(
        !text.contains("llvm.loop"),
        "the loop was not unrolled:\n{text}"
    );
}

/// A loop with a stride known only at run time and a trip count that depends on it. Interleaving
/// its scalar form needs a division before the loop and gains nothing for the many short trips
/// (the sieve of Eratosthenes), so the `AArch64` default of interleaving scalar loops by four is off.
#[test]
fn a_scalar_loop_with_a_run_time_stride_is_not_interleaved() {
    let mut options = Options::host();

    options.runtime_support = false;
    options.null_pointer_check = false;
    options.array_bounds_check = false;
    let mut c = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(e) = c.compile_sources(&[ProgramSource::String(
        "main :: () {}\n#program_export \"mark\"\nmark :: (p: *u8, from: s64, step: s64) #c_call {\n    if step < 2 step = 2;\n    if step > 30000000 step = 30000000;\n    at := from;\n    while at <= 30000000 {\n        p[at] = 1;\n        at += step;\n    }\n}\n".into(),
    )]) {
        panic!("{}", e.render(&c.src.sources));
    }

    let dir = TempDir::new("scalar-interleave");

    for triple in [
        "aarch64-apple-darwin",
        "aarch64-unknown-linux",
        "x86_64-unknown-linux",
    ] {
        let ir = dir.join(format!("{triple}.ll"));
        let target: jaic::target::Target = triple.parse().unwrap();

        emit_object(
            &mut c.out.program,
            &jaic_llvm::Options {
                opt_level: OptLevel::O2,
                target: Some(target),
                codegen: jaic_llvm::Codegen {
                    ir_after: Some(ir.clone()),
                    ..Default::default()
                },
                ..Default::default()
            },
            &dir.join(format!("{triple}.o")),
        )
        .unwrap();

        let text = std::fs::read_to_string(&ir).unwrap();

        assert!(
            !text.contains("vector.body") && !text.contains("udiv"),
            "{triple}: the loop was interleaved:\n{text}"
        );
    }
}

/// `o2.pipeline` is LLVM's `default<O2>` of the pinned release minus [`DROPPED`]: LLVM prints a
/// different list with each release, so a bump of the pin leaves the file stale until it is
/// rebuilt. To regenerate it, replace the lines below the header of
/// `crates/jaic-native/src/o2.pipeline` with the list this test prints, one top-level element
/// per line.
#[test]
fn the_o2_list_is_the_pinned_llvms_default_list_without_the_dropped_passes() {
    let Some(opt) = toolchain::require_pinned_llvm("opt") else {
        return;
    };
    let dir = TempDir::new("o2-list");
    let empty = dir.join("empty.ll");

    std::fs::write(&empty, "").unwrap();

    let printed = checked(
        std::process::Command::new(opt)
            .arg("-passes=default<O2>")
            .arg("-print-pipeline-passes")
            .arg("-disable-verify")
            .arg("-disable-output")
            .arg(&empty),
    );
    let expected = without_dropped(printed.trim());
    let header = include_str!("../../jaic-native/src/o2.pipeline");

    for pass in DROPPED {
        assert!(
            header
                .lines()
                .any(|l| l.starts_with('#') && l.contains(pass)),
            "`{pass}` is dropped by this test but the header of o2.pipeline does not name it"
        );
    }

    let current: String = header
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect();
    let regenerated = split_top_level(&expected).join(",\n");

    assert_eq!(
        current, expected,
        "crates/jaic-native/src/o2.pipeline no longer matches the pinned LLVM's `default<O2>`; \
         replace its list (below the `#` header) with:\n{regenerated}"
    );
}
