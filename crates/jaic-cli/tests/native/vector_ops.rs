//! The element-wise vector operations (`Inst::Vector`, or the lane loop where a backend or a
//! build keeps it) give what the interpreter gives: `tests/compiler/native/vector-ops/main.jai`
//! run with `-interp` and built by each code generator prints the same lines.
use test_support::TempDir;
use test_support::process::checked;

use super::{cranelift_builds_here, exe_path, jaic, repo_root};

#[test]
fn every_vector_operation_matches_the_interpreter() {
    let source = repo_root().join("tests/compiler/native/vector-ops/main.jai");
    let dir = TempDir::new("vector-ops");
    let expected = checked(jaic!().arg("-interp").arg(&source));

    assert!(expected.contains("float32 x4 min "), "{expected}");

    // With debug information a program's own lane procedures stay loops; without it they are
    // vector instructions too.
    let mut builds: Vec<&[&str]> = vec![
        &["-backend", "llvm"],
        &["-backend", "llvm", "-O2"],
        &["-backend", "llvm", "-no_debug_info"],
    ];

    if cranelift_builds_here() {
        builds.push(&["-backend", "cranelift"]);
    }

    if cfg!(all(
        any(target_os = "linux", target_os = "windows"),
        target_arch = "x86_64"
    )) {
        builds.push(&["-backend", "direct"]);
        builds.push(&["-backend", "direct", "-no_debug_info"]);
    }

    for (i, args) in builds.into_iter().enumerate() {
        let exe = exe_path(dir.path(), &format!("vector-ops-{i}"));

        checked(jaic!().args(args).arg(&source).arg("-exe").arg(&exe));

        let output = checked(&mut std::process::Command::new(&exe));

        assert_eq!(output, expected, "{args:?}");
    }
}

/// The same operations inside `#target_features "avx2"` procedures, where they are AVX2
/// instructions (32 bytes a piece), give the lines of the program without it.
#[test]
fn avx2_procedures_match_the_interpreter() {
    let source = repo_root().join("tests/compiler/native/vector-ops/main.jai");
    let expected = checked(jaic!().arg("-interp").arg(&source));

    if !processor_has_avx2() {
        eprintln!("this processor lacks AVX2, so the avx2 build of vector-ops was not run");
        return;
    }

    let dir = TempDir::new("vector-ops-avx2");
    let wide = declared_for(&dir, "avx2");

    avx2_builds_print(&dir, &wide, &expected);

    // `direct`'s `lookup` and `to_bits` reach the procedure only if they are inlined into it.
    if cfg!(target_os = "linux") {
        let objdump = test_support::toolchain::llvm_tool("llvm-objdump")
            .unwrap_or_else(|missing| panic!("{missing}"));
        let exe = exe_path(dir.path(), "disassembled");

        checked(
            jaic!()
                .args(["-backend", "direct"])
                .arg(&wide)
                .arg("-exe")
                .arg(&exe),
        );

        let text = checked(std::process::Command::new(objdump).arg("-d").arg(&exe));

        for instruction in ["vpshufb", "vpmovmskb"] {
            assert!(text.contains(instruction), "no {instruction}");
        }
    }
}

/// 32-byte vectors cross between AVX2 procedures and others the same way in both directions.
#[test]
#[cfg_attr(windows, ignore = "sorts with the C library's qsort")]
fn calls_between_avx2_and_other_procedures() {
    let source = repo_root().join("tests/compiler/native/avx2-calls/main.jai");
    let expected = checked(jaic!().arg("-interp").arg(&source));

    assert!(
        expected.ends_with("sorted with calls: true\n"),
        "{expected}"
    );

    if !processor_has_avx2() {
        eprintln!("this processor lacks AVX2, so avx2-calls was not run natively");
        return;
    }

    avx2_builds_print(&TempDir::new("avx2-calls"), &source, &expected);
}

/// Which NaN's payload a float `+` or `*` of two gives does not depend on the code generator or on
/// the registers it picked.
#[test]
fn two_nans_keep_the_first_payload_through_avx2_arithmetic() {
    let source = repo_root().join("tests/compiler/native/avx2-nans/main.jai");
    let expected = checked(jaic!().arg("-interp").arg(&source));

    assert!(expected.starts_with("a+b 7fc00001 "), "{expected}");

    if !processor_has_avx2() {
        eprintln!("this processor lacks AVX2, so avx2-nans was not run natively");
        return;
    }

    avx2_builds_print(&TempDir::new("avx2-nans"), &source, &expected);
}

/// `vector-ops` with each procedure that works on vectors declared for `feature`, in `dir`.
fn declared_for(dir: &TempDir, feature: &str) -> std::path::PathBuf {
    let source = repo_root().join("tests/compiler/native/vector-ops/main.jai");
    let declared = dir.path().join("main.jai");
    // A Windows checkout may end its lines in CRLF.
    let mut program = std::fs::read_to_string(source)
        .unwrap()
        .replace("\r\n", "\n");

    for header in [
        "check :: ($V: Type)",
        "check_bytes :: ($V: Type)",
        "chain :: ($V: Type)",
        "unaligned :: ()",
        "add_scalar :: (a: Vector($T, $N), b: T) -> Vector(T, N) #no_aoc",
        "multiply_scalar :: (a: Vector($T, $N), b: T) -> Vector(T, N) #no_aoc",
        "less_scalar :: (a: Vector($T, $N), b: T) -> Mask(T, N)",
    ] {
        let start = format!("\n{header} {{\n");

        assert_eq!(program.matches(&start).count(), 1, "{header}");
        program = program.replace(
            &start,
            &format!("\n{header} #target_features \"{feature}\" {{\n"),
        );
    }

    std::fs::write(&declared, program).unwrap();
    declared
}

/// `direct` writes wasm vector operations one lane at a time, and as `simd128` instructions in
/// procedures declared for it.
#[test]
fn wasm_vector_operations_match_the_interpreter() {
    let source = repo_root().join("tests/compiler/native/vector-ops/main.jai");
    let expected = checked(jaic!().arg("-interp").arg(&source));
    let dir = TempDir::new("vector-ops-wasm");
    let simd = declared_for(&dir, "simd128");

    for target in ["wasm32-unknown-wasi", "wasm64-unknown-wasi"] {
        for (i, program) in [&source, &simd].into_iter().enumerate() {
            let module = dir.path().join(format!("{i}-{target}.wasm"));

            checked(
                jaic!()
                    .args(["-backend", "direct", "-target", target])
                    .arg(program)
                    .arg("-exe")
                    .arg(&module),
            );

            let output = checked(
                test_support::toolchain::node()
                    .expect("node is needed to run the wasm builds")
                    .arg("--no-warnings")
                    .arg(test_support::repo::path("tools/wasi_run.ts"))
                    .arg(&module),
            );

            assert_eq!(output, expected, "{target}, {}", program.display());
        }
    }
}

/// `direct` writes arm64 vector operations with NEON.
#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs arm64 Linux programs under qemu-aarch64 on an x86-64 Linux host"
)]
fn arm64_vector_operations_match_the_interpreter() {
    let source = repo_root().join("tests/compiler/native/vector-ops/main.jai");
    let expected = checked(jaic!().arg("-interp").arg(&source));
    let dir = TempDir::new("vector-ops-arm64");
    let program = dir.path().join("vector-ops");

    checked(
        jaic!()
            .args(["-backend", "direct", "-target", "aarch64-unknown-linux-gnu"])
            .arg(&source)
            .arg("-exe")
            .arg(&program),
    );

    let output = checked(
        std::process::Command::new("qemu-aarch64")
            .args(["-L", "/usr/aarch64-linux-gnu"])
            .arg(&program),
    );

    assert_eq!(output, expected);
}

fn processor_has_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    return std::arch::is_x86_feature_detected!("avx2");
    #[cfg(not(target_arch = "x86_64"))]
    false
}

/// `source`, built by every code generator that has AVX2, prints `expected`.
fn avx2_builds_print(dir: &TempDir, source: &std::path::Path, expected: &str) {
    let mut builds: Vec<&[&str]> = vec![
        &["-backend", "llvm"],
        &["-backend", "llvm", "-O2"],
        &["-backend", "llvm", "-no_debug_info"],
    ];

    if cfg!(any(target_os = "linux", target_os = "windows")) {
        builds.push(&["-backend", "direct"]);
        builds.push(&["-backend", "direct", "-no_debug_info"]);
    }

    for (i, args) in builds.into_iter().enumerate() {
        let exe = exe_path(dir.path(), &format!("avx2-{i}"));

        checked(jaic!().args(args).arg(source).arg("-exe").arg(&exe));

        let output = checked(&mut std::process::Command::new(&exe));

        assert_eq!(output, expected, "{args:?}");
    }
}

/// `convert` picks its loop with an `#if` that calls a procedure of the module. Reading the loop runs
/// that code again, which must not end up in the program without the procedure it calls.
#[test]
fn a_lane_loop_under_a_compile_time_condition_builds_optimized() {
    let dir = TempDir::new("vector-ops-condition");
    let source = dir.path().join("main.jai");
    let exe = exe_path(dir.path(), "convert");

    std::fs::write(
        &source,
        "#import \"Basic\";\n#import \"Extensions/SIMD\";\n\nmain :: () {\n    \
         a := splat(Vector(float32, 4), 2.5);\n    \
         print(\"%\\n\", convert(Vector(s32, 4), a).lanes);\n}\n",
    )
    .unwrap();

    for args in [&["-O2"][..], &["-optimized"]] {
        checked(
            jaic!()
                .args(["-backend", "llvm"])
                .args(args)
                .arg(&source)
                .arg("-exe")
                .arg(&exe),
        );

        let output = checked(&mut std::process::Command::new(&exe));

        assert_eq!(output, "[2, 2, 2, 2]\n", "{args:?}");
    }
}

/// One metaprogram, two workspaces and one `-cache`: the unoptimized workspace's code generator
/// keeps lane loops or has few vector instructions, the optimized one's (LLVM) has them all, and
/// neither sees what the other made of the library's procedures, cold or warm.
#[test]
fn workspaces_with_different_backends_share_one_cache() {
    let source = repo_root().join("tests/compiler/native/vector-ops/main.jai");
    let expected = checked(jaic!().arg("-interp").arg(&source));
    let mut backends = vec![];

    if cranelift_builds_here() {
        backends.push("cranelift");
    }

    if cfg!(all(
        any(target_os = "linux", target_os = "windows"),
        target_arch = "x86_64"
    )) {
        backends.push("direct");
    }

    for backend in backends {
        for names in [["plain", "optimized"], ["optimized", "plain"]] {
            let dir = TempDir::new(&format!("vector-ops-workspaces-{backend}"));
            let workspaces: String = names
                .iter()
                .map(|name| {
                    let optimize = if *name == "optimized" {
                        "set_optimization(*options, .OPTIMIZED);"
                    } else {
                        ""
                    };

                    format!(
                        r#"    {{
        w := compiler_create_workspace("{name}");
        options := get_build_options(w);
        {optimize}
        options.output_type = .EXECUTABLE;
        options.output_executable_name = "{name}";
        options.output_path = "{out}";
        set_build_options(options, w);
        add_build_file("{source}", w);
    }}
"#,
                        out = jai_path(dir.path()),
                        source = jai_path(&source),
                    )
                })
                .collect();
            let build = dir.path().join("build.jai");

            std::fs::write(
                &build,
                format!(
                    "#import \"Basic\";\n#import \"Compiler\";\n\n#run {{\n    \
                     set_build_options_dc(.{{ do_output = false }});\n{workspaces}}}\n"
                ),
            )
            .unwrap();

            for run in ["cold", "warm", "warm again"] {
                checked(
                    jaic!()
                        .arg(&build)
                        .args(["-unoptimized_backend", backend, "-cache"])
                        .arg(dir.path().join("cache"))
                        .current_dir(dir.path()),
                );

                for name in names {
                    let exe = exe_path(dir.path(), name);
                    let output = checked(&mut std::process::Command::new(&exe));

                    assert_eq!(output, expected, "{backend}, {names:?}, {run}: {name}");
                    std::fs::remove_file(&exe).unwrap();
                }
            }
        }
    }
}

/// `path` as a Jai string literal holds it on every host.
fn jai_path(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}
