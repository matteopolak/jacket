use super::*;

/// The setups of this repository, as its `jacket.toml` writes them.
pub(super) fn repo_setups() -> Vec<TestSetup> {
    jacket_config::parse(&test_support::repo::read("jacket.toml"))
        .unwrap()
        .test
        .setup
}

/// The names of the setups `files` need, as a run in `root` with the outputs in `output`
/// would find them.
fn needed_names(
    files: &[PathBuf],
    stdlib: &Path,
    root: &Path,
    output: &Path,
    early: bool,
) -> Vec<String> {
    Prerequisites::new(&repo_setups(), root, stdlib)
        .needed(files, output, early)
        .unwrap()
        .into_iter()
        .map(|setup| setup.name)
        .collect()
}

#[test]
fn names_come_from_both_wordings() {
    let text = "ld: library 'mbedtls' not found\nerror: library 'debug-native/developer_tools_debug' not found: looked";

    assert_eq!(
        missing_libraries(text),
        ["mbedtls", "debug-native/developer_tools_debug"]
    );
    assert!(missing_libraries("library 'x' is fine").is_empty());
}

#[test]
fn names_come_from_the_gnu_linker_wording() {
    let text = "/usr/bin/ld: cannot find -lSDL3: No such file or directory\n/usr/bin/ld: cannot find -lmbedtls\ncollect2: error";

    assert_eq!(missing_libraries(text), ["SDL3", "mbedtls"]);
    assert!(missing_libraries("cannot find -l").is_empty());
}

#[test]
fn generated_data_older_than_its_script_is_built_again() {
    let root = std::env::temp_dir().join(format!("jacket-stale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let output = root.join("target");
    let setups = repo_setups();
    let setup = setups
        .iter()
        .find(|s| s.run == "tools/conformance/stdlib/tls.py")
        .unwrap();
    let script = root.join(&setup.run);
    let data = output.join("tls-conformance/expected.jai");

    std::fs::create_dir_all(script.parent().unwrap()).unwrap();
    std::fs::create_dir_all(data.parent().unwrap()).unwrap();
    std::fs::write(&data, "").unwrap();
    std::fs::write(&script, "").unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(60);

    std::fs::File::options()
        .write(true)
        .open(&data)
        .unwrap()
        .set_modified(old)
        .unwrap();

    assert!(!built(setup, &root, &output));
    std::fs::write(&data, "x").unwrap();
    assert!(built(setup, &root, &output));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn data_read_while_compiling_is_built_before_the_programs_are() {
    let root = std::env::temp_dir().join(format!("jacket-early-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let stdlib = root.join("stdlib");
    let output = root.join("target");

    std::fs::create_dir_all(stdlib.join("Extensions/Pack/tests")).unwrap();
    std::fs::create_dir_all(root.join("tools/conformance/pack")).unwrap();
    std::fs::create_dir_all(root.join("tools/portable")).unwrap();
    std::fs::write(root.join("tools/conformance/pack/generate.py"), "").unwrap();
    std::fs::write(root.join("tools/portable/build_portable.py"), "").unwrap();
    let packs = stdlib.join("Extensions/Pack/tests/conformance.jai");

    std::fs::write(
        &packs,
        "#insert #run read(output_path(\"pack-conformance/expected.jai\"));",
    )
    .unwrap();
    let reads = stdlib.join("Extensions/Pack/tests/reads.jai");

    std::fs::write(&reads, "x := \"%/csv-conformance/csvs/a.csv\";").unwrap();
    let names =
        |files: &[PathBuf], early: bool| needed_names(files, &stdlib, &root, &output, early);

    assert_eq!(
        names(std::slice::from_ref(&packs), true),
        ["the Pack conformance data"]
    );
    // Data the tests read when they run waits until they are built.
    assert!(names(std::slice::from_ref(&reads), true).is_empty());
    assert_eq!(
        names(std::slice::from_ref(&reads), false),
        ["the CSV conformance data"]
    );
    std::fs::create_dir_all(output.join("pack-conformance")).unwrap();
    std::fs::write(output.join("pack-conformance/expected.jai"), "").unwrap();
    assert!(names(std::slice::from_ref(&packs), true).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_missing_fixture_or_helper_is_built_only_for_the_tests_that_read_it() {
    let root = std::env::temp_dir().join(format!("jacket-setup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let stdlib = root.join("stdlib");

    std::fs::create_dir_all(stdlib.join("Debug/tests")).unwrap();
    std::fs::create_dir_all(stdlib.join("Zip/tests")).unwrap();
    std::fs::create_dir_all(root.join("tools/portable")).unwrap();
    std::fs::create_dir_all(root.join("tools/conformance")).unwrap();
    std::fs::create_dir_all(root.join("tools/developer_checks")).unwrap();
    std::fs::write(root.join("tools/portable/build_portable.py"), "").unwrap();
    std::fs::write(root.join("tools/conformance/fetch.py"), "").unwrap();
    std::fs::write(
        root.join("tools/developer_checks/build_developer_debug.py"),
        "",
    )
    .unwrap();
    let reads = stdlib.join("Zip/tests/reads.jai");

    std::fs::write(
        &reads,
        "x := \"%/../../../target/portable-tests/zip/a.zip\";",
    )
    .unwrap();
    let plain = stdlib.join("Zip/tests/plain.jai");

    std::fs::write(&plain, "main :: () {}").unwrap();
    let debug = stdlib.join("Debug/tests/ownership.jai");

    std::fs::write(&debug, "main :: () {}").unwrap();
    std::fs::create_dir_all(stdlib.join("Extensions/Time/tests")).unwrap();
    let zones = stdlib.join("Extensions/Time/tests/zones.jai");

    std::fs::write(&zones, "x := \"%/time-conformance/zoneinfo\";").unwrap();

    let output = root.join("target");
    let names = |files: &[PathBuf]| needed_names(files, &stdlib, &root, &output, false);

    assert!(names(std::slice::from_ref(&plain)).is_empty());
    assert_eq!(names(std::slice::from_ref(&reads)), ["the fixture data"]);
    assert_eq!(
        names(std::slice::from_ref(&debug)),
        ["the Debug native helper"]
    );
    assert_eq!(names(&[reads, debug]).len(), 2);
    assert_eq!(names(std::slice::from_ref(&zones)), ["the time zone data"]);

    // Built outputs, or no build scripts (a package), need nothing. The zone data is built
    // apart from the other fixtures, and one does not stand in for the other.
    std::fs::create_dir_all(root.join("target/portable-tests/zip")).unwrap();
    std::fs::create_dir_all(root.join("target/portable-tests/archive-fixtures")).unwrap();
    assert!(names(&[stdlib.join("Zip/tests/reads.jai")]).is_empty());
    assert_eq!(names(std::slice::from_ref(&zones)), ["the time zone data"]);
    std::fs::create_dir_all(root.join("target/time-conformance/zoneinfo")).unwrap();
    assert_eq!(names(std::slice::from_ref(&zones)), ["the time zone data"]);
    std::fs::write(root.join("target/time-conformance/vectors.bin"), "").unwrap();
    assert!(names(std::slice::from_ref(&zones)).is_empty());

    // Every generated suite has its own setup, and is built until the files it reads are
    // there. Each source names a directory of the output directory, as the tests do.
    // What each setup makes is read from `jacket.toml`, as the setup itself reads it.
    let suites: [(&str, &str, &str); 6] = [
        (
            "csv.jai",
            "%/csv-conformance/csvs/a.csv",
            "the CSV conformance data",
        ),
        (
            "unicode.jai",
            "%/unicode-conformance/%",
            "the Unicode text conformance data",
        ),
        (
            "archive.jai",
            "%/archive-conformance",
            "the archive conformance data",
        ),
        (
            "gltf.jai",
            "%/gltf-conformance/validator/test/base/data",
            "the glTF validator data",
        ),
        (
            "cpuid.jai",
            "%/portable-machine/cpuid.bin",
            "the machine fixture data",
        ),
        ("samples.jai", "%/gltf-conformance/samples/Models", ""),
    ];

    std::fs::create_dir_all(stdlib.join("Extensions/Suites/tests")).unwrap();

    for (file, source, what) in suites {
        let test = stdlib.join("Extensions/Suites/tests").join(file);

        std::fs::write(&test, source).unwrap();
        let files = std::slice::from_ref(&test);

        if what.is_empty() {
            // The sample models are a separate download that `data` does not fetch.
            assert!(names(files).is_empty(), "{file}");
            continue;
        }

        assert_eq!(names(files), [what], "{file}");

        let setup = repo_setups()
            .into_iter()
            .find(|setup| setup.name == what)
            .unwrap_or_else(|| panic!("jacket.toml has no setup named {what}"));
        let (outputs, every_run) = (setup.outputs, setup.every_run);

        assert!(!outputs.is_empty(), "{what} names no outputs");

        for (i, output_file) in outputs.iter().enumerate() {
            let path = output.join(output_file.replace('*', "x"));

            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            // What describes the machine is made again however many of its files are there.
            let built = i + 1 == outputs.len() && !every_run;

            assert_eq!(names(files).is_empty(), built, "{file} after {output_file}");
        }
    }

    // The tests read the relocated output directory, so that is where the setup looks: a
    // relocated one that has the data is built, and one that is missing it is not mistaken for
    // the checkout's.
    let moved = root.join("elsewhere");
    let names_in = |output: &Path, file: &PathBuf| {
        needed_names(std::slice::from_ref(file), &stdlib, &root, output, false)
    };

    assert_eq!(names_in(&moved, &zones), ["the time zone data"]);
    std::fs::create_dir_all(moved.join("time-conformance/zoneinfo")).unwrap();
    std::fs::write(moved.join("time-conformance/vectors.bin"), "").unwrap();
    assert!(names_in(&moved, &zones).is_empty());
    std::fs::remove_dir_all(root.join("target/time-conformance")).unwrap();
    assert!(names_in(&moved, &zones).is_empty());
    assert_eq!(names_in(&output, &zones), ["the time zone data"]);
    // The Debug helper is a file of the checkout whatever the output directory is.
    std::fs::remove_dir_all(root.join("tools")).unwrap();
    assert!(names(&[stdlib.join("Debug/tests/ownership.jai")]).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

/// The generated directories a test source names: a `*-conformance` directory (below `%/` or
/// `target/`) with the folder below it, or `portable-machine/`.
fn generated_directories(source: &str) -> Vec<String> {
    let is_name = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    let mut found = Vec::new();

    for (at, _) in source.match_indices("-conformance") {
        let start = source[..at]
            .rfind(|c: char| !is_name(c))
            .map_or(0, |i| i + 1);

        // A path of the output directory, not a name in a comment.
        if !source[..start].ends_with("%/") && !source[..start].ends_with("target/") {
            continue;
        }

        let mut end = at + "-conformance".len();

        if source[end..].starts_with('/') {
            end += 1;
            end += source[end..].find(|c: char| !is_name(c)).unwrap_or(0);
        }

        found.push(source[start..end].to_string());
    }

    if source.contains("portable-machine/") {
        found.push("portable-machine/".into());
    }

    found
}

fn setup(text: &str) -> Vec<TestSetup> {
    jacket_config::parse(text).unwrap().test.setup
}

#[test]
fn a_test_file_that_cannot_be_read_is_an_error_naming_it() {
    let root = std::env::temp_dir().join(format!("jacket-unreadable-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let stdlib = root.join("stdlib");

    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::fs::write(root.join("tools/make.py"), "").unwrap();

    let setups = setup(
        "[[test.setup]]\nname = \"data\"\nrun = \"tools/make.py\"\nmentions = [\"data/\"]\noutputs = [\"data/x\"]\n",
    );
    let missing = stdlib.join("A/tests/gone.jai");
    let mut prerequisites = Prerequisites::new(&setups, &root, &stdlib);
    let error = prerequisites
        .needed(std::slice::from_ref(&missing), &root.join("target"), false)
        .unwrap_err();

    assert!(error.contains(&missing.display().to_string()), "{error}");
    assert!(error.contains("cannot read the test"), "{error}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn outputs_that_describe_the_machine_are_built_again_for_every_run_that_needs_them() {
    let dir = test_support::TempDir::new("every-run");

    dir.write("tools/make.py", "");
    dir.write("stdlib/A/tests/a.jai", "a :: \"one/\"; b :: \"two/\";");
    // Both outputs are there, as after the checkout or its `target/` came from another machine.
    dir.write("target/one/x", "");
    dir.write("target/two/x", "");

    let setups = setup(
        "[[test.setup]]\nname = \"one\"\nrun = \"tools/make.py\"\nmentions = [\"one/\"]\noutputs = [\"one/x\"]\nevery-run = true\n\
         [[test.setup]]\nname = \"two\"\nrun = \"tools/make.py\"\nmentions = [\"two/\"]\noutputs = [\"two/x\"]\n",
    );
    let files = [dir.join("stdlib/A/tests/a.jai")];
    let mut prerequisites = Prerequisites::new(&setups, dir.path(), &dir.join("stdlib"));
    let needed = prerequisites
        .needed(&files, &dir.join("target"), false)
        .unwrap();

    assert_eq!(
        needed.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["one"]
    );
}

#[test]
fn a_test_file_is_read_once_for_every_setup_and_phase() {
    let root = std::env::temp_dir().join(format!("jacket-once-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let stdlib = root.join("stdlib");

    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::fs::create_dir_all(stdlib.join("A/tests")).unwrap();
    std::fs::write(root.join("tools/make.py"), "").unwrap();

    let setups = setup(
        "[[test.setup]]\nname = \"one\"\nrun = \"tools/make.py\"\nmentions = [\"one/\"]\noutputs = [\"one/x\"]\n\
         [[test.setup]]\nname = \"two\"\nrun = \"tools/make.py\"\nmentions = [\"two/\"]\noutputs = [\"two/x\"]\n",
    );
    let test = stdlib.join("A/tests/a.jai");

    std::fs::write(&test, "a :: \"one/\";").unwrap();

    let output = root.join("target");
    let mut prerequisites = Prerequisites::new(&setups, &root, &stdlib);
    let files = std::slice::from_ref(&test);
    let first = prerequisites.needed(files, &output, false).unwrap();

    assert_eq!(first.len(), 1);

    // Changed after the first read: a second read would find `two/` as well.
    std::fs::write(&test, "a :: \"one/\"; b :: \"two/\";").unwrap();
    assert_eq!(
        prerequisites.needed(files, &output, false).unwrap().len(),
        1
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn a_program_that_is_not_a_python_script_runs_as_it_is() {
    let root = std::env::temp_dir().join(format!("jacket-program-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let stdlib = root.join("stdlib");

    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::fs::create_dir_all(stdlib.join("A/tests")).unwrap();

    let program = root.join("tools/make.sh");

    test_support::program::write(
        &program,
        "#!/bin/sh\nmkdir -p target/made && echo \"$1 $MADE_BY\" > target/made/out\n",
    );
    let setups = setup(
        "[[test.setup]]\nname = \"made data\"\nrun = \"tools/make.sh\"\nargs = [\"hello\"]\n\
         mentions = [\"made/\"]\noutputs = [\"made/out\"]\nenv = { MADE_BY = \"{project}\" }\n",
    );
    let test = stdlib.join("A/tests/a.jai");

    std::fs::write(&test, "a :: \"%/made/out\";").unwrap();

    let mut prerequisites = Prerequisites::new(&setups, &root, &stdlib);

    prerequisites
        .prepare_with("/nowhere/python3", &[test], false, false)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(root.join("target/made/out")).unwrap(),
        format!("hello {}\n", root.display())
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_path_in_a_comment_needs_no_data() {
    let stdlib = Path::new("/checkout/stdlib");
    let setups = repo_setups();
    let fixtures = &setups[0];
    let wants = |source: &str| {
        needed_by(
            fixtures,
            Path::new("a.jai"),
            &without_comments(source),
            stdlib,
        )
    };

    assert!(!wants(
        "// output_path(\"portable-tests/zip/a.zip\");\nf :: () {}"
    ));
    assert!(!wants(
        "/* a /* nested */ \"portable-tests/zip/\" */ f :: () {}"
    ));
    assert!(wants("p :: \"%/portable-tests/zip/a.zip\"; // read it"));
    // `//` inside a string is not a comment.
    assert!(wants(
        "u :: \"http://x\"; p :: \"portable-tests/zip/\\\"\";"
    ));
}

#[test]
fn every_generated_directory_the_stdlib_tests_read_has_a_setup() {
    // The tests read what `build_portable.py data` writes, as `%/<directory>/...` below the
    // output directory or `target/<directory>/...` below the checkout.
    let stdlib = test_support::repo::stdlib();
    let setups = repo_setups();
    let mut unbuilt = BTreeSet::new();
    let mut folders = vec![stdlib.clone()];

    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap().flatten() {
            let path = entry.path();

            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|ext| ext == "jai")
                && path.components().any(|c| c.as_os_str() == "tests")
            {
                let source = std::fs::read_to_string(&path).unwrap_or_default();

                for name in generated_directories(&source) {
                    let covered = setups
                        .iter()
                        .any(|setup| setup.mentions.iter().any(|m| name.starts_with(m)));

                    // The sample models are fetched on request, by the tests that say so.
                    if !covered && name != "gltf-conformance/samples" {
                        unbuilt.insert(format!("{name} (read by {})", path.display()));
                    }
                }
            }
        }
    }

    assert!(unbuilt.is_empty(), "no setup builds: {unbuilt:?}");
}

/// A site that refuses a download stops only the tests that read it.
#[test]
fn each_set_of_published_vectors_has_its_own_download() {
    let mut arguments = BTreeSet::new();

    for setup in repo_setups() {
        if setup.run.ends_with("tools/conformance/fetch.py") {
            assert_eq!(setup.args.len(), 1, "{}", setup.name);
            assert_eq!(setup.mentions.len(), 1, "{}", setup.name);
            assert!(arguments.insert(setup.args), "{}", setup.name);
        }
    }

    assert!(arguments.len() > 1, "{arguments:?}");
}

#[test]
fn provided_libraries_name_their_own_recipe() {
    let libraries: BTreeSet<String> = ["generator_platform", "mbedtls", "wgpu_native"]
        .map(String::from)
        .into();
    let lines = library_hints(&libraries);

    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].starts_with("native libraries not built (mbedtls):"));
    assert!(lines[1].contains("generator_platform: tools/ci/package_bindings_helpers.py"));
    assert!(lines[1].contains("wgpu_native: tools/bindings/fetch_wgpu_native.py"));
    assert!(!lines[1].contains("build_native_libs.py"), "{lines:?}");
    assert!(lines[1].contains("package_native_libs.py --dry-run"));
}

#[test]
fn probe_libraries_name_the_command_that_builds_them() {
    let libraries: BTreeSet<String> = [
        "mbedtls",
        "window_gl_probe",
        "thread_sdk_identity",
        "rpmalloc_adaptive_probe",
        "sdl_abi_probe",
    ]
    .map(String::from)
    .into();
    let lines = library_hints(&libraries);

    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].starts_with("native libraries not built (mbedtls):"));
    assert!(lines[0].ends_with("tools/native_libs/build_native_libs.py"));
    assert!(lines[1].contains("(thread_sdk_identity, window_gl_probe)"));
    assert!(lines[1].contains("tools/window_render/window_render_native.py"));
    assert!(lines[2].contains("(rpmalloc_adaptive_probe, sdl_abi_probe)"));
    assert!(lines[2].contains("tools/native_libs/build_ci_native_bindings.py"));
    assert!(
        lines[1..]
            .iter()
            .all(|line| !line.contains("build_native_libs"))
    );
}
