//! `Default_Metaprogram`'s build, driven from a metaprogram the way `jaic meta.jai - ...` runs it.
use std::process::Command;

use test_support::TempDir;

/// `Default_Metaprogram` reads the Jai command-line options that map onto `Build_Options`
/// through its explicit build entry; unsupported old conveniences remain errors.
#[test]
fn default_metaprogram_options() {
    let dir = TempDir::new("cli-default-metaprogram");

    std::fs::write(
        dir.join("meta.jai"),
        "D :: #import \"Default_Metaprogram\";\n#run,stallable D.build();\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("hello.jai"),
        "#import \"Basic\";\nmain :: () { print(\"hi\\n\"); }\n",
    )
    .unwrap();
    let run = |options: &[&str]| {
        test_support::jaic!()
            .args(["meta.jai", "-", "-no_check"])
            .args(options)
            .arg("hello.jai")
            .current_dir(&dir)
            .output()
            .unwrap()
    };
    let ok = run(&[
        "-quiet",
        "-no_color",
        "-no_dce",
        "-msvc_format",
        "-exe",
        "hello_x",
    ]);

    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let executable = dir.join(if cfg!(windows) {
        "hello_x.exe"
    } else {
        "hello_x"
    });
    let child = Command::new(executable).output().unwrap();

    assert!(
        child.status.success(),
        "{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&child.stdout), "hi\n");

    for (options, message) in [
        (&["-bogus"][..], "Unknown option '-bogus'"),
        (&["-os", "plan9"][..], "Unknown option '-os'"),
        (&["-cpu", "mips"][..], "Unknown option '-cpu'"),
        (&["-no_output"][..], "Unknown option '-no_output'"),
    ] {
        let output = run(options);
        let stderr = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );

        assert!(
            !output.status.success() && stderr.contains(message),
            "{options:?}: {stderr}"
        );
    }

    // A folder in `-exe` is where the executable goes, as it is for jaic itself.
    for (options, built) in [
        (&["-exe", "out/app"][..], "out/app"),
        (&["-output_path", "kept", "-exe", "sub/app"], "kept/sub/app"),
    ] {
        let output = run(options);

        assert!(
            output.status.success(),
            "{options:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let built = dir.join(format!("{built}{}", std::env::consts::EXE_SUFFIX));

        assert!(built.is_file(), "{options:?}");
    }

    let missing = test_support::jaic!()
        .args(["-check", "meta.jai", "-", "-no_check", "-exe"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(!missing.status.success());
    assert!(
        format!(
            "{}{}",
            String::from_utf8_lossy(&missing.stdout),
            String::from_utf8_lossy(&missing.stderr)
        )
        .contains("Missing value after -exe")
    );
    let version = test_support::jaic!()
        .args(["-check", "meta.jai", "-", "-no_check", "-version"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(version.status.success());
    assert!(String::from_utf8_lossy(&version.stdout).contains("Jacket"));
}

/// One `default_metaprogram_builds_targets` case: name, driver, its `-run` code, arguments after
/// `-`, build stdout, and the target's stdout.
type Case = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static str,
    Option<&'static str>,
);

/// The default build driven from a metaprogram, over the target programs and plugin in
/// `stdlib/Default_Metaprogram/tests/basics`: it builds a target (twice in one metaprogram),
/// passes `-import_dir` to it, fails when the target does not compile, and runs a plugin's
/// callbacks in order with the options it was given.
#[test]
fn default_metaprogram_builds_targets() {
    let basics = test_support::repo::path("stdlib/Default_Metaprogram/tests/basics");
    let dir = TempDir::new("cli-default-metaprogram-targets");
    let probe = "init A 1\nprepare A\nsource A\ncomplete A\nfinish A\nshutdown A\n";
    let cases: [Case; 6] = [
        (
            "build",
            "build.jai",
            "run_build()",
            &["target.jai"],
            "",
            Some("target ok\n"),
        ),
        (
            "twice",
            "build-twice.jai",
            "run_build_twice()",
            &["target.jai"],
            "",
            Some("target ok\n"),
        ),
        (
            "import",
            "build.jai",
            "run_build()",
            &["-import_dir", "dependency-modules", "import-target.jai"],
            "",
            Some("import ok\n"),
        ),
        (
            "plugin",
            "build.jai",
            "run_build()",
            &[
                "-import_dir",
                "modules",
                "target.jai",
                "+Workflow_Probe",
                "value",
            ],
            probe,
            Some("target ok\n"),
        ),
        (
            "plugin-options",
            "build.jai",
            "run_build()",
            &[
                "-import_dir",
                "modules",
                "-o",
                "-quiet",
                "-no_color",
                "-msvc_format",
                "-no_dce",
                "-no_inline",
                "-no_split",
                "-debug_for",
                "-no_backtrace_on_crash",
                "-context_size",
                "8192",
                "target.jai",
                "+Workflow_Probe",
                "-options",
                "-",
                "first",
                "-literal",
            ],
            probe,
            Some("target ok\n"),
        ),
        (
            "plugin-fails",
            "build.jai",
            "run_build()",
            &[
                "-import_dir",
                "modules",
                "target.jai",
                "+Workflow_Probe",
                "-fail",
            ],
            "init A 1\nPlugin initialization failed.\nshutdown A\n",
            None,
        ),
    ];

    for (name, driver, run, arguments, stdout, target) in cases {
        let output = test_support::jaic!()
            .arg(driver)
            .args(["-run", run, "-", "-output_path"])
            .arg(dir.path())
            .args(["-exe", name])
            .args(arguments)
            .current_dir(&basics)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert!(output.status.success(), "{name}: {stderr}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            stdout,
            "{name}: {stderr}"
        );
        let executable = dir.join(if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.into()
        });

        match target {
            Some(want) => {
                let child = Command::new(&executable).output().unwrap();

                assert!(child.status.success(), "{name}: the target failed");
                assert_eq!(String::from_utf8_lossy(&child.stdout), want, "{name}");
            }
            None => assert!(!executable.exists(), "{name}: built a target"),
        }
    }

    let invalid = test_support::jaic!()
        .args(["build.jai", "-run", "run_build()", "-", "-output_path"])
        .arg(dir.path())
        .args(["-exe", "invalid", "invalid-target.jai"])
        .current_dir(&basics)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&invalid.stderr);

    assert!(!invalid.status.success(), "{stderr}");
    assert!(
        stderr.contains("unknown identifier `missing_target_procedure`"),
        "{stderr}"
    );
}
