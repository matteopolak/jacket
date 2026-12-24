//! A `jaic` that cannot be started is named by its path.

use std::path::Path;
use std::process::Command;

use test_support::TempDir;

#[test]
fn the_compiler_that_did_not_start_is_named_by_its_path() {
    let dir = TempDir::new("jacket-start-failure");
    let jacket = dir.join(format!("jacket{}", std::env::consts::EXE_SUFFIX));
    let jaic = dir.join(format!("jaic{}", std::env::consts::EXE_SUFFIX));

    std::fs::copy(Path::new(env!("CARGO_BIN_EXE_jacket")), &jacket).unwrap();
    // Present, so jacket picks it, and not startable: Unix gives the error a missing file gets,
    // Windows says it is not a program.
    std::fs::write(&jaic, "#!/nowhere/sh\n").unwrap();
    make_executable(&jaic);
    dir.write("main.jai", "main :: () {}\n");

    for command in ["build", "run"] {
        let out = Command::new(&jacket)
            .args([command, "main.jai"])
            .current_dir(dir.path())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&out.stderr);
        let named = jaic::canonicalize(&jaic).unwrap();

        assert!(!out.status.success(), "{stderr}");
        assert!(
            stderr.contains(&format!("could not start `{}`", named.display())),
            "{stderr}"
        );
    }
}

#[cfg(unix)]
fn make_executable(file: &Path) {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Windows goes by the file's name.
#[cfg(windows)]
fn make_executable(_file: &Path) {
}
