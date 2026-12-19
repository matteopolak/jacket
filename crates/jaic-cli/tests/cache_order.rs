//! Ours: a build that takes kept bodies from `-cache` places its functions as the build that kept
//! them did. The warm build numbers some functions in another order (it makes a struct's
//! `__init_` function later, for one), so a backend that placed them by number, or broke a tie
//! between two functions of one size by number, would move them.

/// Programs whose warm build numbers functions in another order than their cold build: the
/// debug-information fixture moves `__init_` functions, and `over-aligned-allocation` swaps two
/// functions of one size.
const PROGRAMS: [&str; 2] = [
    "tests/compiler/native/debug-info/main.jai",
    "tests/compiler/regressions/over-aligned-allocation.jai",
];

/// The functions of the executable `exe`, in address order.
fn functions(exe: &std::path::Path) -> Vec<String> {
    let nm = test_support::toolchain::llvm_tool("llvm-nm").unwrap_or_else(|e| panic!("{e}"));
    let listed = std::process::Command::new(&nm)
        .args(["--numeric-sort", "--defined-only"])
        .arg(exe)
        .output()
        .expect("llvm-nm runs");

    String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(
            |line| match line.split_whitespace().collect::<Vec<_>>()[..] {
                [_, "t" | "T", name] => Some(name.to_string()),
                _ => None,
            },
        )
        .collect()
}

/// Builds each of [`PROGRAMS`] with `backend` twice over one cache, and fails unless the warm
/// build places its functions as the cold one did.
fn cold_and_warm_place_functions_alike(backend: &str) {
    for program in PROGRAMS {
        let source = test_support::repo::path(program);
        let dir = test_support::TempDir::new(&format!("cache-order-{backend}"));
        let cache = dir.path().join("cache");
        let build = |name: &str| {
            let exe = dir.path().join(name);
            let out = test_support::jaic!()
                .args(["-backend", backend, "-quiet", "-cache"])
                .arg(&cache)
                .arg("-exe")
                .arg(&exe)
                .arg(&source)
                .current_dir(source.parent().unwrap())
                .output()
                .expect("jaic runs");

            assert!(
                out.status.success(),
                "{program}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            functions(&exe)
        };
        let cold = build("cold");
        let warm = build("warm");

        assert!(cold.len() > 10, "{program}: {cold:?}");
        assert_eq!(cold, warm, "{program}");
    }
}

#[test]
fn direct_places_the_functions_of_a_warm_build_as_the_cold_build() {
    cold_and_warm_place_functions_alike("direct");
}

#[test]
fn cranelift_places_the_functions_of_a_warm_build_as_the_cold_build() {
    cold_and_warm_place_functions_alike("cranelift");
}
