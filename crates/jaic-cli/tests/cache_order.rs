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
        let (Some(cold), Some(warm)) = (build("cold"), build("warm")) else {
            return;
        };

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
