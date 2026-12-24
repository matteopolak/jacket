//! Every stdlib module type-checks for every target OS, including the code nothing calls.
//!
//! `jaic -check -no_dce -os <os> -cpu <cpu>` on a program that only imports the module checks every
//! procedure body and declaration in it, so code for other platforms and procedures no test
//! calls cannot hide type errors. Modules that refuse a target on purpose (`#assert(OS == ...)`)
//! are listed in `tests/compiler/stdlib-targets.txt` with the first error they stop at; the test fails when
//! a module fails that is not listed, fails differently, or passes although it is listed.
//! The plugin loader's declared generated body needs its real empty compile-time initialization
//! before unused-code checking, including when imported by `Default_Metaprogram`.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use test_support::TempDir;

/// `os-cpu` names; the CPU is always given, so the result does not depend on the host's.
const TARGETS: [&str; 11] = [
    "linux-x64",
    "linux-arm64",
    "linux-x86",
    "macos-x64",
    "macos-arm64",
    "windows-x64",
    "windows-arm64",
    "android-x64",
    "android-arm64",
    "ios-arm64",
    "wasm",
];

/// The targets this run checks: all, or with `JACKET_STDLIB_TARGETS_OS` those of one system.
fn targets() -> Vec<&'static str> {
    let Some(os) = jacket_config::env::STDLIB_TARGETS_OS.non_empty() else {
        return TARGETS.to_vec();
    };
    let os = os.to_string_lossy().into_owned();
    let named: Vec<_> = TARGETS
        .into_iter()
        .filter(|target| target.split('-').next() == Some(os.as_str()))
        .collect();

    assert!(
        !named.is_empty(),
        "JACKET_STDLIB_TARGETS_OS names no target: `{os}`"
    );
    named
}

/// Whether `key` (`Module os-cpu`) fails because compile-time code calls a foreign procedure of
/// another OS, which only a host of that OS can run. The same program passes there, so the
/// result does not say anything about the module on the other hosts.
fn depends_on_host(key: &str, error: &str) -> bool {
    let host = if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    };
    let target = key.rsplit(' ').next().unwrap_or("");

    error.contains("is not available here") && target.split('-').next() != Some(host)
}

/// Whether a listed error comes from a host other than this one: a foreign procedure that is
/// not available there, or a module that only builds on a Windows host (`linux_build`).
fn listed_for_another_host(error: &str) -> bool {
    error.contains("is not available here") || error.contains("`WINDOWS_HOST` is false")
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `stdlib/X.jai` and `stdlib/X/module.jai`, by import name, and jaic's extension modules as
/// `Extensions/X`.
fn modules(stdlib: &Path, skip: &[String]) -> Vec<String> {
    let mut names = modules_in(stdlib, "", skip);

    names.extend(modules_in(stdlib, "Extensions", skip));
    names
}

/// The modules of `stdlib/folder`, named `folder/X` (`X` for the stdlib itself).
fn modules_in(stdlib: &Path, folder: &str, skip: &[String]) -> Vec<String> {
    let prefix = if folder.is_empty() {
        String::new()
    } else {
        format!("{folder}/")
    };
    let mut names: Vec<String> = std::fs::read_dir(stdlib.join(folder))
        .unwrap()
        .filter_map(|e| {
            let path = e.unwrap().path();
            // A folder's whole name (`freetype-2.12.1`), a file's without `.jai`.
            let name = if path.is_dir() {
                path.file_name()
            } else {
                path.file_stem()
            }?
            .to_str()?
            .to_string();
            let module = if path.is_dir() {
                path.join("module.jai").is_file()
            } else {
                path.extension().is_some_and(|x| x == "jai")
            };

            module.then(|| format!("{prefix}{name}"))
        })
        .filter(|name| !skip.contains(name))
        .collect();

    for entry in std::fs::read_dir(stdlib.join(folder)).unwrap() {
        let entry = entry.unwrap();

        if !entry.file_type().unwrap().is_dir() {
            continue;
        }

        let name = entry.file_name().to_string_lossy().into_owned();

        // Private implementation roots are checked through their importing
        // facades; application imports must not admit them. Extensions are
        // collected separately with their public prefix.
        if folder.is_empty() && matches!(name.as_str(), "internal" | "Extensions") {
            continue;
        }

        nested_modules(&entry.path(), &format!("{prefix}{name}"), &mut names);
    }

    names.retain(|name| !skip.contains(name));
    names.sort();
    names.dedup();
    names
}

fn nested_modules(directory: &Path, prefix: &str, names: &mut Vec<String>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let entry = entry.unwrap();

        if !entry.file_type().unwrap().is_dir() {
            continue;
        }

        // A module's tests hold their own helper modules; those are not stdlib modules.
        if entry.file_name() == "tests" {
            continue;
        }

        let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());

        if entry.path().join("module.jai").is_file() {
            names.push(name.clone());
        }

        nested_modules(&entry.path(), &name, names);
    }
}

#[test]
fn discovery_covers_nested_public_facades_without_importing_private_fragments() {
    let root = TempDir::new(&format!("nested-module-discovery-{}", std::process::id()));

    for file in [
        "A/module.jai",
        "A/Child/module.jai",
        "A/fragments/helper.jai",
        "internal/Hidden/module.jai",
        "Extensions/Test/module.jai",
    ] {
        let file = root.join(file);

        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }

    assert_eq!(modules(&root, &[]), ["A", "A/Child", "Extensions/Test"]);
    assert_eq!(
        modules(&root, &["A/Child".into()]),
        ["A", "Extensions/Test"]
    );
}

/// The expectations file: `skip Module` lines and `Module os: file: message` lines.
fn expectations(text: &str) -> (Vec<String>, BTreeMap<String, String>) {
    let mut skip = Vec::new();
    let mut failures = BTreeMap::new();

    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(name) = line.strip_prefix("skip ") {
            skip.push(name.trim().to_string());
        } else {
            let (key, error) = line.split_once(": ").expect("`Module os: error` line");

            failures.insert(key.to_string(), error.to_string());
        }
    }

    (skip, failures)
}

/// The first error of a failed check, as `file: message` with the stdlib path and the line and
/// column removed so that unrelated edits to the file do not change it.
fn first_error(stderr: &str, stdlib: &str) -> String {
    let line = stderr
        .lines()
        .find(|l| l.contains(": error["))
        .unwrap_or("no error message");
    let line = line.replace(stdlib, "");
    let (location, rest) = line.split_once(": error[").unwrap_or(("", &line));
    let message = rest.split_once("]: ").map_or(rest, |(_, m)| m);
    let file = location.split(':').next().unwrap_or("");

    format!("{file}: {message}")
}

/// The share of the module and target pairs this run checks: `JACKET_STDLIB_TARGETS_PART=K/N` takes
/// every Nth pair from the Kth, so CI can spread the check over N jobs. Unset, it checks them all.
fn part() -> (usize, usize) {
    let Some(value) = jacket_config::env::STDLIB_TARGETS_PART.get() else {
        return (0, 1);
    };
    let parsed = value
        .split_once('/')
        .and_then(|(k, n)| Some((k.parse::<usize>().ok()?, n.parse::<usize>().ok()?)));

    match parsed {
        Some((k, n)) if (1..=n).contains(&k) => (k - 1, n),
        _ => panic!("JACKET_STDLIB_TARGETS_PART must be K/N with 1 <= K <= N, not `{value}`"),
    }
}

#[test]
fn every_stdlib_module_checks_for_every_target() {
    let root = root().canonicalize().unwrap();
    let stdlib = root.join("stdlib");
    let stdlib_prefix = format!("{}/", stdlib.display());
    let listed = root.join("tests/compiler/stdlib-targets.txt");
    let (skip, expected) = expectations(&std::fs::read_to_string(&listed).unwrap());
    let dir = TempDir::new(&format!("stdlib-targets-{}", std::process::id()));

    let (part, parts) = part();
    let all_jobs: Vec<(String, &str)> = modules(&stdlib, &skip)
        .into_iter()
        .flat_map(|m| targets().into_iter().map(move |os| (m.clone(), os)))
        .collect();

    assert!(
        !all_jobs.is_empty(),
        "stdlib/target catalogue must not be empty"
    );
    let jobs: Vec<_> = all_jobs
        .into_iter()
        .enumerate()
        .filter(|(index, _)| index % parts == part)
        .map(|(_, job)| job)
        .collect();
    let checked: BTreeSet<String> = jobs.iter().map(|(m, os)| format!("{m} {os}")).collect();
    let next = Mutex::new(jobs.into_iter());
    let actual = Mutex::new(BTreeMap::new());
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get);

    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let Some((module, os)) = next.lock().unwrap().next() else {
                        return;
                    };
                    let source = dir.join(format!("{}.{os}.jai", module.replace('/', "-")));
                    let initialization = if matches!(
                        module.as_str(),
                        "Metaprogram_Plugins" | "Default_Metaprogram"
                    ) {
                        include_str!(
                            "../../../stdlib/Metaprogram_Plugins/tests/plugin-initialization.jai"
                        )
                    } else {
                        ""
                    };

                    std::fs::write(
                        &source,
                        format!("{initialization}\n#import \"{module}\";\nmain :: () {{}}\n"),
                    )
                    .unwrap();
                    let (target_os, cpu) = os.split_once('-').unwrap_or((os, ""));
                    let mut command = test_support::jaic!();

                    command
                        .arg("-check")
                        .arg(&source)
                        .args(["-no_dce", "-os", target_os]);

                    if !cpu.is_empty() {
                        command.args(["-cpu", cpu]);
                    }

                    // From the stdlib folder, jaic names its files relative to it.
                    let output = command
                        .env("JAIC_STDLIB", &stdlib)
                        .current_dir(&stdlib)
                        .output()
                        .unwrap();

                    if !output.status.success() {
                        let stderr = String::from_utf8_lossy(&output.stderr);

                        actual.lock().unwrap().insert(
                            format!("{module} {os}"),
                            first_error(&stderr, &stdlib_prefix),
                        );
                    }
                }
            });
        }
    });

    let actual = actual.into_inner().unwrap();
    let mut problems = Vec::new();

    for (key, error) in &actual {
        match expected.get(key) {
            None if depends_on_host(key, error) => {}
            None => problems.push(format!("new failure: {key}: {error}")),
            Some(want) if listed_for_another_host(want) => {}
            Some(want) if want != error => {
                problems.push(format!("{key} now fails with `{error}` (listed: `{want}`)"));
            }
            Some(_) => {}
        }
    }

    for (key, error) in &expected {
        if checked.contains(key) && !actual.contains_key(key) && !listed_for_another_host(error) {
            problems.push(format!(
                "{key} passes now: remove it from tests/compiler/stdlib-targets.txt"
            ));
        }
    }

    assert!(
        problems.is_empty(),
        "{} of the stdlib/target checks differ from tests/compiler/stdlib-targets.txt:\n{}",
        problems.len(),
        problems.join("\n")
    );
}

/// The extension modules among the roots that CI runs on 32-bit Linux (`tools/dev/<cpu>-roots.txt`)
/// type-check for that target, unused code included: a 64-bit length handed to a 32-bit `size_t` is an error
/// there that no 64-bit target shows.
#[test]
fn extension_roots_of_the_32_bit_linux_targets_check() {
    let root = root();
    let stdlib = root.join("stdlib");
    let dir = TempDir::new(&format!("stdlib-32-bit-{}", std::process::id()));
    let mut problems = Vec::new();

    for (cpu, list) in [("x86", "i686-roots.txt"), ("arm", "armv7-roots.txt")] {
        let text = std::fs::read_to_string(root.join("tools/dev").join(list)).unwrap();

        for module in text.lines().filter(|l| l.starts_with("Extensions/")) {
            let importable = stdlib.join(module).join("module.jai").is_file()
                || stdlib.join(format!("{module}.jai")).is_file();

            if !importable {
                continue;
            }

            let source = dir.join(format!("{}.{cpu}.jai", module.replace('/', "-")));

            std::fs::write(&source, format!("#import \"{module}\";\nmain :: () {{}}\n")).unwrap();

            let output = test_support::jaic!()
                .arg("-check")
                .arg(&source)
                .args(["-no_dce", "-os", "linux", "-cpu", cpu])
                .env("JAIC_STDLIB", &stdlib)
                .current_dir(&stdlib)
                .output()
                .unwrap();

            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);

                problems.push(format!(
                    "{module} linux-{cpu}: {}",
                    first_error(&stderr, &format!("{}/", stdlib.display()))
                ));
            }
        }
    }

    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
