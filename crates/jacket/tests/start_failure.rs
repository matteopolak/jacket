//! A `jaic` that cannot be started is named by its path.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use test_support::TempDir;

#[test]
fn the_compiler_that_did_not_start_is_named_by_its_path() {
    let dir = TempDir::new("jacket-start-failure");
    let jacket = dir.join("jacket");
    let jaic = dir.join("jaic");

    std::fs::copy(Path::new(env!("CARGO_BIN_EXE_jacket")), &jacket).unwrap();
    // Present, so jacket picks it, and not startable: the error the system gives is the one a
    // missing file gets.
    dir.write("jaic", "#!/nowhere/sh\n");
    std::fs::set_permissions(&jaic, std::fs::Permissions::from_mode(0o755)).unwrap();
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
