//! A `jacket.toml` that lists the project's `build.jai` in `[project] entry` must not change how
//! `src/main.jai` (the program that metaprogram builds) is checked and answered.
use std::path::{Path, PathBuf};

use test_support::lsp::project;
use test_support::lsp::server::{Doc, Server, Setup};

const BUILD: &str = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
    set_build_options_dc(.{do_output = false});\n    w := compiler_create_workspace(\"app\");\n    \
    options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
    set_build_options(options, w);\n    add_build_file(\"src/main.jai\", w);\n}\n";

const MAIN: &str = "#import \"Basic\";\nhelper :: (x: int) -> int { return x * 2; }\n\
    main :: () {\n    answer := helper(21);\n    print(\"%\\n\", answer);\n}\n";

/// The messages of the type errors published for `doc`.
fn check_errors(server: &mut Server, doc: &Doc) -> Vec<String> {
    server
        .diagnostics(doc)
        .into_iter()
        .filter(|d| d.code == "check")
        .map(|d| d.message)
        .collect()
}

fn check(name: &str, toml: Option<&str>) {
    check_with(name, toml, "build.jai", BUILD);
}

fn check_with(name: &str, toml: Option<&str>, build_path: &str, build: &str) {
    check_via(name, toml, build_path, build, &|dir| {
        Some(dir.to_path_buf())
    });
}

/// `via` gives the folder the editor opens the project by (a symlink to it, a case variant);
/// `None` skips the check where the platform cannot do that.
fn check_via(
    name: &str,
    toml: Option<&str>,
    build_path: &str,
    build: &str,
    via: &dyn Fn(&Path) -> Option<PathBuf>,
) {
    let mut files = vec![(build_path, build), ("src/main.jai", MAIN)];

    if let Some(toml) = toml {
        files.push(("jacket.toml", toml));
    }

    let dir = project(name, &files);
    let Some(editor_dir) = via(&dir) else {
        return;
    };
    let mut server = Setup::stdlib().workspace_at(&editor_dir).start();
    let main = server.open_disk("src/main.jai");
    let errors = check_errors(&mut server, &main);
    let input = format!("{name}: {files:#?}");

    assert_eq!(errors, Vec::<String>::new(), "{input}");
    let hover = server
        .try_hover(&main, "answer :=")
        .unwrap_or_else(|| panic!("{input}\nno hover"))
        .text;

    assert!(hover.contains("answer: s64"), "{input}\n{hover}");
    let def = server.definition(&main, "helper(21)");

    assert_eq!(def.len(), 1, "{input}\n{def:?}");
    assert_eq!(def[0].uri, main.uri(), "{input}");
    assert_eq!(def[0].range.start, main.position("helper ::"), "{input}");
}

#[test]
fn without_a_toml() {
    check("none", None);
}

#[test]
fn toml_without_the_build_file() {
    check("main-only", Some("[project]\nentry = [\"src/main.jai\"]\n"));
}

#[test]
fn toml_with_only_the_build_file() {
    check("build-only", Some("[project]\nentry = [\"build.jai\"]\n"));
}

#[test]
fn toml_with_the_build_file_and_main() {
    check(
        "both",
        Some("[project]\nentry = [\"build.jai\", \"src/main.jai\"]\n"),
    );
}

#[test]
fn toml_with_main_then_the_build_file() {
    check(
        "both-reversed",
        Some("[project]\nentry = [\"src/main.jai\", \"build.jai\"]\n"),
    );
}

/// The path the metaprogram adds is computed, so no text scan can follow it to `src/main.jai`.
#[test]
fn computed_main_path_with_the_build_file_listed() {
    let build = BUILD.replace(
        "add_build_file(\"src/main.jai\", w);",
        "add_build_file(tprint(\"%/src/main.jai\", #filepath), w);",
    );

    for (name, toml) in [
        ("computed-none", None),
        (
            "computed-build",
            Some("[project]\nentry = [\"build.jai\"]\n"),
        ),
        (
            "computed-both",
            Some("[project]\nentry = [\"build.jai\", \"src/main.jai\"]\n"),
        ),
    ] {
        check_with(name, toml, "build.jai", &build);
    }
}

/// The build file lives in a folder of its own and reaches `src/main.jai` with `../`.
#[test]
fn build_file_in_a_subfolder() {
    let build = BUILD.replace("\"src/main.jai\"", "\"../src/main.jai\"");

    for (name, toml) in [
        ("sub-none", None),
        (
            "sub-build",
            Some("[project]\nentry = [\"tools/build.jai\"]\n"),
        ),
    ] {
        check_with(name, toml, "tools/build.jai", &build);
    }
}

const BUILD_TOML: Option<&str> = Some("[project]\nentry = [\"build.jai\"]\n");

/// Every spelling of the one `src/main.jai` the build file may add.
#[test]
fn spellings_of_the_added_path() {
    for (name, spelled) in [
        ("dot", "./src/main.jai"),
        ("double-slash", "src//main.jai"),
        ("dot-dot", "src/../src/main.jai"),
        ("up-and-back", "../{DIR}/src/main.jai"),
    ] {
        for toml in [None, BUILD_TOML] {
            // `{DIR}` is the project folder's own name.
            let leaf = format!("jailsp-buildfile-{name}-{}", std::process::id());
            let path = spelled.replace("{DIR}", &leaf);
            let build = BUILD.replace("\"src/main.jai\"", &format!("\"{path}\""));

            check_with(name, toml, "build.jai", &build);
        }
    }
}

#[cfg(unix)]
#[test]
fn project_opened_through_a_symlink() {
    for toml in [None, BUILD_TOML] {
        check_via("symlink", toml, "build.jai", BUILD, &|dir| {
            let leaf = dir.file_name().unwrap().to_string_lossy().into_owned();
            let link = dir.with_file_name(format!("{leaf}-link"));
            let _ = std::fs::remove_file(&link);

            std::os::unix::fs::symlink(dir, &link).ok()?;
            Some(link)
        });
    }
}

/// The editor reports the folder in another case where the disk ignores case.
#[test]
fn project_opened_with_another_case() {
    for toml in [None, BUILD_TOML] {
        check_via("case", toml, "build.jai", BUILD, &|dir| {
            let upper = PathBuf::from(dir.to_string_lossy().to_uppercase());
            // Only where the disk treats both spellings as one folder.
            (upper != *dir && upper.is_dir()).then_some(upper)
        });
    }
}

/// An absolute path with `.` and a doubled slash in it.
#[test]
fn computed_untidy_absolute_path() {
    let build = BUILD.replace(
        "add_build_file(\"src/main.jai\", w);",
        "path := tprint(\"%/./src//main.jai\", #filepath);\n    add_build_file(path, w);",
    );

    check_with("abs-odd", BUILD_TOML, "build.jai", &build);
}

/// A build file that hands its own workspace's `import_path` on to the program it creates, as
/// `get_build_options().import_path` lists it, keeps the module folders `jacket.toml` names: they
/// are the build file's own, not ones it adds, so the next compile hands them to it again.
#[test]
fn project_module_folders_the_build_file_passes_on() {
    let build = "#import \"Basic\";\n#import \"Compiler\";\n#run build();\nbuild :: () {\n    \
        set_build_options_dc(.{do_output = false});\n    w := compiler_create_workspace(\"app\");\n    \
        options := get_build_options(w);\n    options.output_type = .NO_OUTPUT;\n    \
        paths: [..] string;\n    array_add(*paths, tprint(\"%../\", #filepath));\n    \
        for get_build_options(get_current_workspace()).import_path array_add(*paths, it);\n    \
        options.import_path = paths;\n    set_build_options(options, w);\n    \
        add_build_file(tprint(\"%tests/shared_tests.jai\", #filepath), w);\n}\n";
    let tests = "#import \"Basic\";\n#import \"Shared\";\nmain :: () {\n    \
        print(\"%\\n\", shared_value());\n}\n";
    let dir = project(
        "build-passes-import-path-on",
        &[
            (
                "app/jacket.toml",
                "[project]\nentry = [\"build.jai\"]\nimport-path = [\"../libs\"]\n",
            ),
            ("app/build.jai", build),
            ("app/tests/shared_tests.jai", tests),
            (
                "libs/Shared/module.jai",
                "shared_value :: () -> int { return 7; }\n",
            ),
        ],
    );
    let app = dir.join("app");
    let mut server = Setup::stdlib().workspace_at(&app).start();
    let doc = server.open_disk("tests/shared_tests.jai");

    assert_eq!(
        check_errors(&mut server, &doc),
        Vec::<String>::new(),
        "{build}\n{tests}"
    );
}
