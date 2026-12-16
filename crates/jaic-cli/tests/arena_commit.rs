//! The allocator commits memory as programs use it, on every OS.
//!
//! mimalloc reserves a 1 GiB arena at the first allocation. By default it also commits the
//! arena's segments eagerly wherever the OS overcommits, which is Linux but not macOS or
//! Windows, so a check of hello world held about 40 MiB more resident memory there. jaic turns
//! eager commit off before the first allocation (`jaic-native`, `allocator.rs`).
#[cfg(all(feature = "mimalloc", target_os = "linux"))]
#[test]
fn the_arena_is_not_committed_eagerly() {
    use test_support::TempDir;

    let dir = TempDir::new("arena-commit");
    let file = dir.join("main.jai");

    std::fs::write(&file, "main :: () {}\n").unwrap();
    // The settings it prints are those the arena was made with; 2 is mimalloc's default, which
    // means "eager where the OS overcommits". Setting the variable too shows jaic's choice wins.
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(&file)
        .args(["-check", "-no_color"])
        .env("MIMALLOC_VERBOSE", "1")
        .env("MIMALLOC_ARENA_EAGER_COMMIT", "2")
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    let option = stderr
        .lines()
        .find(|line| line.contains("'arena_eager_commit'"))
        .unwrap_or_else(|| panic!("mimalloc printed no arena option in {stderr}"));

    assert_eq!(
        option.split(':').next_back().unwrap().trim(),
        "0",
        "{option}"
    );
}
