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

/// Builds each of [`PROGRAMS`] with `backend` twice over one cache, and fails unless the warm
/// build places its functions as the cold one did.
fn cold_and_warm_place_functions_alike(backend: &str) {
    for program in PROGRAMS {
        let source = test_support::repo::path(program);
        let dir = test_support::TempDir::new(&format!("cache-order-{backend}"));
        let cache = dir.path().join("cache");
        let build = |name: &str| {
            let exe = dir
                .path()
                .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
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
            test_support::toolchain::function_symbols(&exe)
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

/// Programs whose warm build makes their data in another order than the cold build, and has none
/// of what a `#modify` the cold build ran left behind.
const DATA_PROGRAMS: [&str; 4] = [
    "examples/basics/main.jai",
    "examples/files/main.jai",
    // Lane procedures of a kept unit and of the program: their vector instructions are put in
    // again by the warm build.
    "tests/compiler/native/vector-ops/main.jai",
    "tests/compiler/regressions/leak-scan-modify.jai",
];

/// [`write_the_same_bytes`] for each of [`DATA_PROGRAMS`] and this machine.
fn cold_and_warm_write_the_same_bytes(backend: &str) {
    write_the_same_bytes(&DATA_PROGRAMS, backend, &[]);
}

/// Builds each of `programs` for `target` (arguments that name one) twice over one cache, to the
/// same place, and fails unless the two executables are the same bytes.
fn write_the_same_bytes(programs: &[&str], backend: &str, target: &[&str]) {
    let suffix = if target.contains(&"wasm") {
        ".wasm"
    } else {
        std::env::consts::EXE_SUFFIX
    };

    for program in programs {
        // Our own code generator writes unoptimized builds only.
        let levels: &[&str] = if backend == "direct" {
            &["-O0"]
        } else {
            &["-O0", "-O2"]
        };

        for &optimization in levels {
            let source = test_support::repo::path(program);
            let dir = test_support::TempDir::new(&format!("cache-bytes-{backend}"));
            let cache = dir.path().join("cache");
            let exe = dir.path().join(format!("out{suffix}"));
            let build = || {
                let out = test_support::jaic!()
                    .args(target)
                    .args(["-backend", backend, optimization, "-quiet", "-cache"])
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
                std::fs::read(&exe).expect("the build wrote it")
            };
            let cold = build();
            let warm = build();

            // Not `assert_eq!`: it would print both executables.
            assert!(
                cold == warm,
                "{program} {optimization}: {} bytes cold, {} warm",
                cold.len(),
                warm.len()
            );
        }
    }
}

#[test]
fn llvm_writes_a_warm_build_as_the_cold_build() {
    cold_and_warm_write_the_same_bytes("llvm");
}

#[test]
fn direct_writes_a_warm_build_as_the_cold_build() {
    cold_and_warm_write_the_same_bytes("direct");
}

/// A WebAssembly module holds the names of the files its code is written in, which are read in
/// another order, or not at all, when bodies are taken from the cache.
#[test]
fn a_warm_wasm_build_writes_the_same_bytes_as_the_cold_build() {
    for backend in ["direct", "llvm"] {
        write_the_same_bytes(&["examples/files/main.jai"], backend, &["-os", "wasm"]);
    }
}
