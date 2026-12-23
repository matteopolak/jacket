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
