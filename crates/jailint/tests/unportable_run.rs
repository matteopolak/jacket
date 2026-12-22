//! `unportable_run`: a run is read past the calls every machine answers, to the one that not
//! every machine can make.
use std::process::Command;

use test_support::TempDir;

/// A Windows build's run that reads its environment, random bytes and a long path name before
/// it starts a process.
const PROGRAM: &str = r#"#if OS == .WINDOWS {
    kernel32 :: #library,system "kernel32";
    bcrypt :: #library,system "bcrypt";
    GetEnvironmentVariableW :: (name: *u16, buffer: *u16, size: u32) -> u32 #foreign kernel32;
    BCryptGenRandom :: (algorithm: *void, buffer: *u8, size: u32, flags: u32) -> s32 #foreign bcrypt;
    GetLongPathNameW :: (path: *u16, buffer: *u16, size: u32) -> u32 #foreign kernel32;
    CreateProcessW :: (application: *u16, command: *u16, process: *void, thread: *void, inherit: s32, flags: u32, environment: *void, directory: *u16, startup: *void, information: *void) -> s32 #foreign kernel32;

    #run {
        name := u16.[#char "X", 0];
        seed: [4] u8;

        GetEnvironmentVariableW(name.data, null, 0);
        BCryptGenRandom(null, seed.data, 4, 2);
        GetLongPathNameW(name.data, null, 0);
        CreateProcessW(null, null, null, null, 0, 0, null, null, null, null);
    }
}

main :: () {}
"#;

#[test]
fn a_windows_run_is_read_past_its_portable_calls() {
    let root = TempDir::new("unportable-run-windows");

    std::fs::write(
        root.join("jacket.toml"),
        "[lint.rules]\nunportable_run = \"warn\"\n\n[lint.portability]\ntargets = [\"windows\"]\n",
    )
    .unwrap();
    std::fs::write(root.join("a.jai"), PROGRAM).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_jailint"))
        .current_dir(&root)
        .args(["--color", "never", "."])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("this `#run` calls `CreateProcessW`"),
        "{stdout}{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
