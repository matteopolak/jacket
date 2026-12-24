//! `jaic -deps`: the source files a compile read.
use std::path::Path;
use std::process::Output;

use test_support::TempDir;

fn deps(file: &Path, extra: &[&str]) -> Output {
    test_support::jaic!()
        .arg(file)
        .arg("-deps")
        .args(extra)
        .output()
        .unwrap()
}

fn lines(output: &Output) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.is_empty())
        // Paths are compared with `/` separators on every host.
        .map(|line| line.replace('\\', "/"))
        .collect()
}

#[test]
fn lists_loaded_imported_and_prelude_files() {
    let dir = TempDir::new("deps-list");

    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\n#load \"part.jai\";\nmain :: () { print(\"%\\n\", part_value()); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("part.jai"),
        "part_value :: () -> s32 { return 1; }\n",
    )
    .unwrap();
    let output = deps(&dir.join("main.jai"), &[]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let files = lines(&output);
    let has = |suffix: &str| files.iter().any(|f| f.ends_with(suffix));

    assert!(has("main.jai"), "{files:?}");
    assert!(has("part.jai"), "{files:?}");
    assert!(has("Basic/module.jai"), "{files:?}");
    assert!(has("prelude/module.jai"), "{files:?}");
    assert!(
        files.iter().all(|f| Path::new(f).is_absolute()),
        "{files:?}"
    );
    assert!(
        files.windows(2).all(|pair| pair[0] < pair[1]),
        "sorted and unique"
    );
    // Nothing else is written.
    assert!(!dir.join("main").exists());
}

#[test]
fn a_program_that_does_not_compile_lists_nothing() {
    let dir = TempDir::new("deps-error");

    std::fs::write(dir.join("main.jai"), "main :: () { missing(); }\n").unwrap();
    let output = deps(&dir.join("main.jai"), &[]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        output.stdout.is_empty(),
        "nothing is listed for a failed compile"
    );
}

#[test]
fn files_of_a_plugins_program_are_listed() {
    let dir = TempDir::new("deps-plugin");

    std::fs::write(
        dir.join("main.jai"),
        "#load \"part.jai\";\nmain :: () { part(); }\n",
    )
    .unwrap();
    std::fs::write(dir.join("part.jai"), "part :: () {}\n").unwrap();
    let output = deps(&dir.join("main.jai"), &["+Check"]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let files = lines(&output);
    let has = |suffix: &str| files.iter().any(|f| f.ends_with(suffix));

    assert!(has("part.jai"), "{files:?}");
    assert!(has("Check/module.jai"), "{files:?}");
}

#[test]
fn deps_cannot_be_combined_with_interp() {
    let dir = TempDir::new("deps-interp");

    std::fs::write(dir.join("main.jai"), "main :: () {}\n").unwrap();
    let output = deps(&dir.join("main.jai"), &["-interp"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("`-deps` and `-interp`"));
}

fn program(dir: &TempDir) -> std::path::PathBuf {
    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\n#load \"part.jai\";\nmain :: () { print(\"%\\n\", part_value()); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("part.jai"),
        "part_value :: () -> s32 { return 1; }\n",
    )
    .unwrap();
    dir.join("main.jai")
}

fn jaic(file: &Path, extra: &[&str]) -> Output {
    test_support::jaic!()
        .arg(file)
        .args(extra)
        .current_dir(file.parent().unwrap())
        .output()
        .unwrap()
}

#[test]
fn deps_file_matches_deps_in_check_mode() {
    let dir = TempDir::new("deps-file-check");
    let main = program(&dir);
    let printed = lines(&deps(&main, &[]));
    let list = dir.join("main.deps");
    let output = jaic(&main, &["-check", "-deps_file", list.to_str().unwrap()]);

    assert!(output.status.success());
    let written = std::fs::read_to_string(&list).unwrap().replace('\\', "/");

    assert_eq!(written.lines().collect::<Vec<_>>(), printed);
    assert!(output.stdout.is_empty(), "the list goes to the file only");
}

#[test]
fn deps_file_is_written_by_a_build() {
    let dir = TempDir::new("deps-file-build");
    let main = program(&dir);
    let printed = lines(&deps(&main, &[]));
    let list = dir.join("main.deps");
    let output = jaic(
        &main,
        &[
            "-quiet",
            "-exe",
            "app",
            "-deps_file",
            list.to_str().unwrap(),
        ],
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let written = std::fs::read_to_string(&list).unwrap().replace('\\', "/");

    assert_eq!(written.lines().collect::<Vec<_>>(), printed);
}

#[test]
fn deps_file_is_written_by_interp() {
    let dir = TempDir::new("deps-file-interp");
    let main = program(&dir);
    let list = dir.join("main.deps");
    let output = jaic(&main, &["-interp", "-deps_file", list.to_str().unwrap()]);

    assert!(output.status.success());
    let written = std::fs::read_to_string(&list).unwrap().replace('\\', "/");

    assert!(
        written.lines().any(|f| f.ends_with("part.jai")),
        "{written}"
    );
}

#[test]
fn deps_file_is_not_written_for_a_failed_compile() {
    let dir = TempDir::new("deps-file-error");

    std::fs::write(dir.join("main.jai"), "main :: () { missing(); }\n").unwrap();
    let list = dir.join("main.deps");
    let output = jaic(
        &dir.join("main.jai"),
        &["-check", "-deps_file", list.to_str().unwrap()],
    );

    assert_eq!(output.status.code(), Some(1));
    assert!(!list.exists());
}

/// `Default_Metaprogram` runs the Check plugin only when `+Check` asks for it; `-no_check` is
/// accepted and does nothing.
#[test]
fn default_metaprogram_loads_check_only_when_asked() {
    let dir = TempDir::new("deps-default-check");

    std::fs::write(
        dir.join("meta.jai"),
        "D :: #import \"Default_Metaprogram\";\n#run,stallable D.build();\n",
    )
    .unwrap();
    std::fs::write(dir.join("hello.jai"), "main :: () {}\n").unwrap();
    let listed = |after: &[&str]| {
        let mut extra = vec!["-", "hello.jai"];

        extra.extend_from_slice(after);
        let output = deps(&dir.join("meta.jai"), &extra);

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        lines(&output)
            .iter()
            .any(|f| f.ends_with("Check/module.jai"))
    };

    assert!(!listed(&[]));
    assert!(!listed(&["-no_check", "-no_check_bindings"]));
    assert!(listed(&["+Check"]));
}

/// What compile-time code opens for reading is listed, there or not, unless the build wrote it.
#[test]
fn files_compile_time_code_opens_are_listed() {
    let dir = TempDir::new("deps-opened");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();

    write(
        "main.jai",
        r#"
#import "Basic";
#import "Compiler";
#import "File";

TEXT :: #run read_here("data.txt");

read_here :: (name: string) -> string {
    text, ok := read_entire_file(tprint("%/%", #filepath, name), log_errors = false);
    return ifx ok then text else "";
}

#run {
    set_build_options_dc(.{ do_output = false });
    read_here("missing.txt");
    write_entire_file(tprint("%/made.txt", #filepath), "made");
    read_here("made.txt");
    read_here("changed.txt");
    write_entire_file(tprint("%/changed.txt", #filepath), "after");
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    add_build_file(tprint("%/program.jai", #filepath), w);
}

main :: () { read_here("at-run-time.txt"); }
"#,
    );
    write(
        "program.jai",
        r#"
#import "Basic";
#import "File";
#run {
    read_entire_file(tprint("%/inner.txt", #filepath));
    read_entire_file(tprint("%/made.txt", #filepath));
}
main :: () {}
"#,
    );
    write("data.txt", "data");
    write("inner.txt", "inner");

    // Each target opens files with its own calls.
    for target in [&[][..], &["-os", "windows"], &["-os", "linux"]] {
        write("changed.txt", "before");
        std::fs::remove_file(dir.join("made.txt")).ok();
        opened_are_listed(&dir, target);
        // What the build made is there already when it runs again, and is still no input.
        write("changed.txt", "before");
        opened_are_listed(&dir, target);
    }
}

fn opened_are_listed(dir: &TempDir, target: &[&str]) {
    let output = deps(&dir.join("main.jai"), target);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let files = lines(&output);
    let texts: Vec<&str> = files
        .iter()
        .filter(|f| f.ends_with(".txt"))
        .filter_map(|f| f.rsplit('/').next())
        .collect();

    assert_eq!(
        texts,
        ["changed.txt", "data.txt", "inner.txt", "missing.txt"],
        "{target:?}: {files:?}"
    );
    assert!(
        files
            .iter()
            .all(|f| Path::new(f).is_absolute() && Path::new(f) != dir.path()),
        "{files:?}"
    );
}

/// The same through C streams, and for a file that is written under another name first.
#[test]
fn files_opened_as_c_streams_and_renamed_ones_are_told_apart() {
    let dir = TempDir::new("deps-streams");
    let folder = dir.path().display().to_string().replace('\\', "/");

    std::fs::write(dir.join("read.txt"), "read").unwrap();
    std::fs::write(
        dir.join("main.jai"),
        format!(
            r#"
libc :: #library,system "libc";
fopen :: (path: *u8, mode: *u8) -> *void #foreign libc;
fclose :: (file: *void) -> s32 #foreign libc;
rename :: (from: *u8, to: *u8) -> s32 #foreign libc;

#run {{
    fclose(fopen("{folder}/read.txt", "r"));
    fopen("{folder}/missing.txt", "r");
    fopen("{folder}/no-folder/unwritten.txt", "w");
    fclose(fopen("{folder}/part.txt", "wb"));
    rename("{folder}/part.txt", "{folder}/whole.txt");
    fclose(fopen("{folder}/whole.txt", "rb"));
}}

main :: () {{}}
"#
        ),
    )
    .unwrap();
    let output = deps(&dir.join("main.jai"), &[]);

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let texts: Vec<String> = lines(&output)
        .iter()
        .filter(|f| f.ends_with(".txt"))
        .filter_map(|f| f.rsplit('/').next().map(String::from))
        .collect();

    assert_eq!(texts, ["missing.txt", "read.txt"]);
}
