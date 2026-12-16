//! The allocator commits memory as programs use it, on every OS.
//!
//! mimalloc reserves a 1 GiB arena at the first allocation. By default it also commits the
//! arena's segments eagerly wherever the OS overcommits, which is Linux but not macOS or
//! Windows, so a check of hello world held about 40 MiB more resident memory there. jaic turns
//! eager commit off before the first allocation (`jaic-native`, `allocator.rs`), and shortens how
//! long a freed page stays committed.
#[cfg(all(feature = "mimalloc", target_os = "linux"))]
mod linux {
    use test_support::TempDir;

    /// The value mimalloc settled on for `option` when a check of hello world ran with the
    /// variable `MIMALLOC_<OPTION>` set to `default`: the variable is mimalloc's own default
    /// route, so jaic's setting winning shows in what is printed.
    fn setting(option: &str, default: &str) -> String {
        let dir = TempDir::new("arena-commit");
        let file = dir.join("main.jai");

        std::fs::write(&file, "main :: () {}\n").unwrap();
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_jaic"))
            .arg(&file)
            .args(["-check", "-no_color"])
            .env("MIMALLOC_VERBOSE", "1")
            .env(format!("MIMALLOC_{}", option.to_uppercase()), default)
            .env(
                "JAIC_STDLIB",
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
            )
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{stderr}");
        let line = stderr
            .lines()
            .find(|line| line.contains(&format!("'{option}'")))
            .unwrap_or_else(|| panic!("mimalloc printed no {option} option in {stderr}"));

        line.split(':').next_back().unwrap().trim().to_string()
    }

    #[test]
    fn the_arena_is_not_committed_eagerly() {
        // 2 is mimalloc's default, which means "eager where the OS overcommits".
        assert_eq!(setting("arena_eager_commit", "2"), "0");
    }

    #[test]
    fn freed_pages_go_back_to_the_system_after_ten_milliseconds() {
        assert_eq!(setting("purge_delay", "1000"), "10");
    }
}
