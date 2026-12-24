//! Every program in `examples/` passes `jaic -check` for each OS it supports. A file that another
//! example `#load`s is part of that program and is checked through it (a workspace's sections, the
//! notes API of the HTTP examples). A new example must be added to `PROGRAMS` and have a case in
//! `tests/corpus/examples.json`, which `tools/differential/jaic_sweep.py examples` runs.
use std::path::{Path, PathBuf};
use std::process::Command;

const ALL: &[&str] = &["linux", "windows", "macos", "wasm"];
const NATIVE: &[&str] = &["linux", "windows", "macos"];
const NO_WINDOW: &str = "draws into a Window_Creation window; the browser has no Window_Type";
const NO_SOCKETS: &str = "Extensions/Http needs sockets, which the browser has not";
const NO_FIBERS: &str = "uses Extensions/Io, whose fibers cannot switch stacks in the browser";
const NO_FILES: &str = "reads and writes the file system, which the browser sandbox has not";

/// Each program, the OSes it is checked for, and why the others are left out.
const PROGRAMS: &[(&str, &[&str], &str)] = &[
    (
        "android-hello/main.jai",
        &["android"],
        "an Android app: it builds with `jacket build --target android`",
    ),
    (
        "ios-hello/main.jai",
        &["ios"],
        "an iOS app: it builds with `jacket build --target ios-simulator`",
    ),
    ("arrays-and-strings/main.jai", ALL, ""),
    ("basics/main.jai", ALL, ""),
    ("compile-time-record/main.jai", ALL, ""),
    ("files/main.jai", ALL, ""),
    ("foreign-libraries/main.jai", ALL, ""),
    ("machine/main.jai", ALL, ""),
    ("memory/main.jai", ALL, ""),
    ("metaprogramming/main.jai", ALL, ""),
    ("polymorphism/main.jai", ALL, ""),
    ("raymarch/main.jai", ALL, ""),
    ("raymarch-gpu/main.jai", ALL, ""),
    ("runtime-safety/main.jai", ALL, ""),
    ("sum/main.jai", ALL, ""),
    ("textured-cube/main.jai", ALL, ""),
    ("threads/main.jai", ALL, ""),
    ("type-variants/main.jai", ALL, ""),
    ("using-records/main.jai", ALL, ""),
    ("webgpu-compute/main.jai", ALL, ""),
    ("webgpu-raymarch/main.jai", NATIVE, NO_WINDOW),
    ("webgpu-triangle/main.jai", NATIVE, NO_WINDOW),
    ("http/client.jai", NATIVE, NO_SOCKETS),
    ("http/crud.jai", NATIVE, NO_SOCKETS),
    ("http/crud_test.jai", NATIVE, NO_SOCKETS),
    ("http/middleware.jai", NATIVE, NO_SOCKETS),
    ("editor/main.jai", NATIVE, NO_WINDOW),
    ("editor/smoke.jai", NATIVE, NO_FILES),
    ("ui-gallery/main.jai", NATIVE, NO_WINDOW),
    ("kvdb/main.jai", NATIVE, NO_FIBERS),
    ("chat/main.jai", NATIVE, NO_FIBERS),
    ("inventory/main.jai", NATIVE, NO_FIBERS),
    ("mirror/main.jai", NATIVE, NO_FIBERS),
    ("sitegen/main.jai", NATIVE, NO_FILES),
    ("seek/main.jai", NATIVE, NO_FILES),
    ("chess/main.jai", NATIVE, NO_FILES),
    ("gltf-render/main.jai", NATIVE, NO_FILES),
    ("imageview/main.jai", NATIVE, NO_WINDOW),
    ("chip8/main.jai", NATIVE, NO_WINDOW),
    ("chip8/tools/asm/main.jai", NATIVE, NO_FILES),
    ("music/main.jai", NATIVE, NO_WINDOW),
    ("term/main.jai", NATIVE, NO_WINDOW),
    ("traceview/main.jai", NATIVE, NO_WINDOW),
    ("traceview/tools/record/main.jai", NATIVE, NO_FILES),
    ("game2d/game/main.jai", NATIVE, NO_WINDOW),
    ("game3d/game/main.jai", NATIVE, NO_WINDOW),
    ("game2d/server/main.jai", NATIVE, NO_SOCKETS),
    ("game2d/loadtest/main.jai", NATIVE, NO_SOCKETS),
    ("game2d/tools/assetgen/main.jai", NATIVE, NO_FILES),
    ("engine/editor/main.jai", NATIVE, NO_WINDOW),
    ("engine/games/hello/main.jai", ALL, ""),
    ("engine/games/nav_demo/main.jai", ALL, ""),
    ("engine/games/net_minimal/main.jai", ALL, ""),
    ("engine/games/particles_demo/main.jai", ALL, ""),
    ("engine/games/web_demo/main.jai", ALL, ""),
    ("engine/games/arena/main.jai", ALL, ""),
    ("engine/games/arena/server.jai", NATIVE, NO_SOCKETS),
    // The scripted games and their tools are programs through the build files that compile them with
    // their scripts (see `built_by_a_build`): their own roots call `register_scripts`, which only
    // that build writes. Checking a build file checks the whole scripted program, and `-os` reaches it.
    ("engine/games/scripted_demo/build.jai", ALL, ""),
    ("engine/games/showcase/build.jai", ALL, ""),
    ("engine/games/showcase/tools/build_headless.jai", ALL, ""),
    ("engine/games/showcase/tools/build_screenshots.jai", ALL, ""),
];

/// Build files that need arguments after `-`, with the OSes each is checked for: the editor built
/// with a project's scripts and plugins, the hot-reload libraries of a project's two folders, and the
/// editor's screenshot tool.
const BUILDS: &[(&str, &[&str], &[&str], &str)] = &[
    (
        "engine/editor/build.jai",
        &["../games/showcase"],
        NATIVE,
        NO_WINDOW,
    ),
    (
        "engine/editor/hot_build.jai",
        &["../games/showcase", "scripts", "scripts.lib"],
        NATIVE,
        NO_WINDOW,
    ),
    (
        "engine/editor/hot_build.jai",
        &["../games/showcase", "editor", "plugins.lib"],
        NATIVE,
        NO_WINDOW,
    ),
    (
        "engine/editor/tools/build_screenshot.jai",
        &["../../games/showcase"],
        NATIVE,
        NO_WINDOW,
    ),
];

fn examples_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples")
}

fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();

        // jacket's output folder (marked with a `CACHEDIR.TAG`, left by `jacket test` or `jacket build` in
        // `examples/`) holds generated files, not examples.
        if path.is_dir() {
            if !path.join("CACHEDIR.TAG").exists() {
                jai_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "jai") {
            out.push(path);
        }
    }
}

/// The files `file` names in a `#load "..."` or `#import,file "..."`, resolved next to it: both put
/// the file in the program of the file that names it. A directive may follow an `#if` or an `else` on
/// its line, so it is found anywhere before a `//` comment.
fn loads(file: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(file).unwrap();
    let dir = file.parent().unwrap();

    text.lines()
        .filter_map(|line| {
            let code = line.split("//").next().unwrap();
            let start = ["#load \"", "#import,file \""]
                .iter()
                .find_map(|directive| Some(code.find(directive)? + directive.len()))?;

            code[start..].split('"').next()
        })
        .map(|name| dir.join(name).canonicalize().unwrap())
        .collect()
}

/// Whether a build file next to `file` compiles it: one that calls `build_with_scripts` or
/// `build_hot_library` (`modules/Script_Build`) and names `file` in a string, as the root of the
/// program it builds (`root = "main.jai"`, `tprint("%/scripted_main.jai", #filepath)`). The root is not
/// `#load`-ed or imported by anything; the build adds it, with the project's scripts, to a workspace.
fn built_by_a_build(file: &Path) -> bool {
    let name = file.file_name().unwrap().to_string_lossy();

    std::fs::read_dir(file.parent().unwrap())
        .unwrap()
        .any(|entry| {
            let sibling = entry.unwrap().path();

            sibling != file
                && sibling.extension().is_some_and(|e| e == "jai")
                && std::fs::read_to_string(&sibling).is_ok_and(|text| {
                    (text.contains("build_with_scripts") || text.contains("build_hot_library"))
                        && (text.contains(&format!("\"{name}\""))
                            || text.contains(&format!("/{name}\"")))
                })
        })
}

/// Whether `file` is compiled by the scripted build next to it: a project folder holding a `build.jai`
/// that calls `build_with_scripts` has its `scripts/` (game code) and `editor/` (editor plugins)
/// folders added to the program by `modules/Script_Build`, not `#load`-ed, so those files are part of
/// that build.
fn built_with_scripts(file: &Path) -> bool {
    file.ancestors().skip(1).any(|folder| {
        let project = folder.parent().filter(|_| {
            folder
                .file_name()
                .is_some_and(|n| n == "scripts" || n == "editor")
        });

        project.is_some_and(|project| {
            std::fs::read_to_string(project.join("build.jai"))
                .is_ok_and(|build| build.contains("build_with_scripts("))
        })
    })
}

fn is_test(file: &Path) -> bool {
    relative(file).split('/').any(|part| part == "tests")
}

fn relative(path: &Path) -> String {
    let root = examples_dir().canonicalize().unwrap();
    jacket_config::slashed(path.strip_prefix(&root).unwrap())
}

#[test]
fn every_example_is_a_listed_program_or_loaded_by_one() {
    let mut files = Vec::new();

    jai_files(&examples_dir().canonicalize().unwrap(), &mut files);
    // A test may `#load` a program to call its procedures; that program is still one of its own.
    let loaded: Vec<PathBuf> = files
        .iter()
        .filter(|file| !is_test(file))
        .flat_map(|file| loads(file))
        .collect();

    let mut orphans = Vec::new();

    for file in &files {
        let name = relative(file);
        let listed = PROGRAMS.iter().any(|(program, ..)| *program == name)
            || BUILDS.iter().any(|(program, ..)| *program == name);
        // A local module is `#import`-ed by the programs next to it, and checked through them.
        let module = file.file_name().is_some_and(|n| n == "module.jai");
        // The files of a `tests/` folder are built together by `jacket test`, not one by one.
        let test = is_test(file);
        let built = built_with_scripts(file) || built_by_a_build(file);

        if !(listed || module || test || built || loaded.contains(file)) {
            orphans.push(format!("examples/{name}"));
        }

        assert!(
            !(listed && loaded.contains(file)),
            "examples/{name} is #load-ed by another example, so it is not a program of its own"
        );
    }

    assert!(
        orphans.is_empty(),
        "neither in PROGRAMS, a module, a test, built by a build file, nor #load-ed by another example:\n{}",
        orphans.join("\n")
    );

    for (program, oses, reason) in PROGRAMS
        .iter()
        .map(|(program, oses, reason)| (program, oses, reason))
        .chain(
            BUILDS
                .iter()
                .map(|(program, _, oses, reason)| (program, oses, reason)),
        )
    {
        assert!(
            examples_dir().join(program).is_file(),
            "examples/{program} is gone"
        );
        assert_eq!(
            reason.is_empty(),
            oses.len() == ALL.len(),
            "examples/{program}: give the reason exactly when an OS is left out"
        );
    }
}

/// Checks every example program that supports `os` (and the builds with their arguments) with
/// `jaic -check -os`. One test per OS, so the OSes run side by side and none outlasts a test limit
/// in a slow (instrumented) build.
fn every_example_program_checks_on(os: &str) {
    let cases: Vec<(&str, &[&str])> = PROGRAMS
        .iter()
        .map(|(program, oses, _)| (*program, &[][..], *oses))
        .chain(
            BUILDS
                .iter()
                .map(|(program, args, oses, _)| (*program, *args, *oses)),
        )
        .filter(|(.., oses)| oses.contains(&os))
        .map(|(program, args, _)| (program, args))
        .collect();
    let mut failures = Vec::new();

    for (program, args) in cases {
        let output = test_support::jaic!()
            .arg(examples_dir().join(program))
            .args(["-check", "-quiet", "-os", os])
            // What follows `-` is the build's own command line.
            .args(if args.is_empty() {
                vec![]
            } else {
                [&["-"][..], args].concat()
            })
            .output()
            .unwrap();

        if !output.status.success() {
            failures.push(format!(
                "examples/{program} -os {os}:\n{}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
    }

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_example_program_checks_on_linux() {
    every_example_program_checks_on("linux");
}

#[test]
fn every_example_program_checks_on_windows() {
    every_example_program_checks_on("windows");
}

#[test]
fn every_example_program_checks_on_macos() {
    every_example_program_checks_on("macos");
}

#[test]
fn every_example_program_checks_on_wasm() {
    every_example_program_checks_on("wasm");
}

#[test]
fn every_example_program_checks_on_android() {
    every_example_program_checks_on("android");
}

#[test]
fn every_example_program_checks_on_ios() {
    every_example_program_checks_on("ios");
}

/// The tests above cover every OS an example is listed for.
#[test]
fn every_os_an_example_lists_has_a_test_of_its_own() {
    let tested = ["linux", "windows", "macos", "wasm", "android", "ios"];

    for (program, oses, _) in PROGRAMS
        .iter()
        .map(|(program, oses, reason)| (program, oses, reason))
        .chain(
            BUILDS
                .iter()
                .map(|(program, _, oses, reason)| (program, oses, reason)),
        )
    {
        for os in *oses {
            assert!(
                tested.contains(os),
                "examples/{program} is checked for {os}, which no test runs"
            );
        }
    }
}

/// Whether git ignores `path` (false when git is not available).
fn git_ignores(path: &Path) -> bool {
    Command::new("git")
        .args(["check-ignore", "-q"])
        .arg(path)
        .current_dir(examples_dir())
        .status()
        .is_ok_and(|status| status.success())
}

/// Every folder of `examples/` is one workspace with a case of the same name in the corpus, which
/// the sweep runs and (with `bundle`) the browser bundle lists.
#[test]
fn every_example_folder_has_a_corpus_case() {
    let corpus: serde_json::Value = serde_json::from_slice(
        &std::fs::read(examples_dir().join("../tests/corpus/examples.json")).unwrap(),
    )
    .unwrap();
    let cases = corpus["cases"].as_array().unwrap();
    let mut folders = Vec::new();

    for entry in std::fs::read_dir(examples_dir()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();

        // Hidden folders (editor and agent state), jacket's output folder (marked with a
        // `CACHEDIR.TAG`, left by `jacket test` in `examples/`) and folders git ignores (build
        // output) are not examples.
        if path.is_dir()
            && !name.starts_with('.')
            && !path.join("CACHEDIR.TAG").exists()
            && !git_ignores(&path)
        {
            folders.push(name);
        }
    }

    assert!(!folders.is_empty());

    for folder in &folders {
        let case = cases
            .iter()
            .find(|case| case["directory"] == format!("examples/{folder}"))
            .unwrap_or_else(|| {
                panic!("examples/{folder} has no case in tests/corpus/examples.json")
            });

        assert_eq!(
            case["id"],
            folder.as_str(),
            "the case of examples/{folder} is named for it"
        );
        let main = case["main"].as_str().unwrap();

        assert!(
            PROGRAMS
                .iter()
                .any(|(program, ..)| *program == format!("{folder}/{main}")),
            "examples/{folder}/{main} is not in PROGRAMS"
        );
    }

    for case in cases {
        let directory = case["directory"].as_str().unwrap();

        assert!(
            folders
                .iter()
                .any(|folder| directory == format!("examples/{folder}")),
            "{directory} is gone"
        );
    }
}
