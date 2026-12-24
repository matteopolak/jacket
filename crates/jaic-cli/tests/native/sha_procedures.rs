//! The SHA procedures of `Extensions/SIMD` (`sha256h`, `sha256rnds2`, ...) in native programs: the
//! digest and agreement tests of `stdlib/Extensions/SIMD/tests/sha.jai` pass with each backend, and
//! the executable holds the instructions of both architectures (the x86 ones are only inspected on
//! a host that cannot run them).
use std::process::Command;

use test_support::process::checked;
use test_support::{TempDir, toolchain};

use super::{cranelift_builds_here, exe_path, jaic, repo_root};

const ARM: [&str; 14] = [
    "sha1c",
    "sha1p",
    "sha1m",
    "sha1h",
    "sha1su0",
    "sha1su1",
    "sha256h",
    "sha256h2",
    "sha256su0",
    "sha256su1",
    "sha512h",
    "sha512h2",
    "sha512su0",
    "sha512su1",
];

const X86: [&str; 7] = [
    "sha1rnds4",
    "sha1nexte",
    "sha1msg1",
    "sha1msg2",
    "sha256rnds2",
    "sha256msg1",
    "sha256msg2",
];

/// The mnemonics of the disassembly of `exe`, without the vector arrangement suffix (`sha256h.4s`).
fn mnemonics(exe: &std::path::Path) -> Vec<String> {
    checked(toolchain::command("llvm-objdump").arg("-d").arg(exe))
        .lines()
        .filter_map(|line| line.split('\t').nth(1))
        .filter_map(|code| code.split_whitespace().next())
        .map(|word| word.split('.').next().unwrap_or(word).to_string())
        .collect()
}

/// Builds the test for `target` (the host when `None`) with `backend`. Cranelift must write the build
/// where it supports the target; elsewhere (arm64 Windows) LLVM writes it and the build says so.
fn build(backend: &str, target: Option<&str>, dir: &TempDir, name: &str) -> std::path::PathBuf {
    let source = repo_root().join("stdlib/Extensions/SIMD/tests/sha.jai");
    let exe = exe_path(dir, name);
    let mut command = jaic!();

    command
        .env("JAIC_PROGRESS", "plain")
        .args(["-backend", backend]);

    if let Some(target) = target {
        command.args(["-target", target]);
    }

    let build = command
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .current_dir(source.parent().unwrap())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&build.stderr);

    assert!(build.status.success(), "{backend} {target:?}: {stderr}");
    // Cranelift leaves a program to LLVM where it cannot build the target, and for the `#asm`
    // blocks that ask an x86-64 processor what it has.
    let x86 = target.map_or(cfg!(target_arch = "x86_64"), |t| t.starts_with("x86_64"));
    let refused = if backend != "cranelift" {
        None
    } else if target.is_none() && !cranelift_builds_here() {
        Some("the target")
    } else {
        x86.then_some("an `#asm` block")
    };

    match refused {
        Some(what) => assert!(
            stderr.contains(&format!("fallback: Cranelift does not support {what}")),
            "{backend} {target:?}: {stderr}"
        ),
        None => assert!(
            !stderr.contains("fallback"),
            "{backend} {target:?}: {stderr}"
        ),
    }

    exe
}

#[test]
fn sha_procedures_pass_and_use_the_instructions() {
    sha_procedures_with(&["llvm", "cranelift"]);
}

/// The same with our own code generator (`crates/jaic-direct/src/lib.rs`). Not on Windows x64,
/// where it computes the SHA instructions with ordinary operations (`x64/intrinsics.rs`, `sha`).
#[test]
#[cfg(not(all(windows, target_arch = "x86_64")))]
fn sha_procedures_pass_and_use_the_instructions_with_direct() {
    sha_procedures_with(&["direct"]);
}

/// [`sha_procedures_pass_and_use_the_instructions`] for each of `backends`.
fn sha_procedures_with(backends: &[&str]) {
    if !toolchain::require_all(&["llvm-objdump"]) {
        return;
    }

    let dir = TempDir::new(&format!("native-sha-procedures-{}", backends.join("-")));
    let host_is_arm = cfg!(target_arch = "aarch64");
    // The other architecture of the host's operating system, where a cross build links.
    let other = match (cfg!(target_os = "macos"), host_is_arm) {
        (true, true) => Some("x86_64-apple-darwin"),
        (true, false) => Some("aarch64-apple-darwin"),
        _ => None,
    };

    for &backend in backends {
        let exe = build(backend, None, &dir, &format!("host-{backend}"));
        let run = Command::new(&exe).output().unwrap();

        assert_eq!(
            String::from_utf8_lossy(&run.stdout),
            "ok\n",
            "{backend}: {}",
            String::from_utf8_lossy(&run.stderr)
        );

        let (own, foreign) = if host_is_arm {
            (&ARM[..], &X86[..])
        } else {
            (&X86[..], &ARM[..])
        };
        let words = mnemonics(&exe);

        for name in own {
            assert!(words.iter().any(|w| w == name), "{backend}: no {name}");
        }

        for name in foreign {
            assert!(
                !words.iter().any(|w| w == name),
                "{backend}: {name} on this host"
            );
        }

        if let Some(target) = other {
            let words = mnemonics(&build(
                backend,
                Some(target),
                &dir,
                &format!("other-{backend}"),
            ));

            for name in if host_is_arm {
                &X86[..]
            } else {
                &ARM[..]
            } {
                assert!(
                    words.iter().any(|w| w == name),
                    "{backend} {target}: no {name}"
                );
            }
        }
    }
}
