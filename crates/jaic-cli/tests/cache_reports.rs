//! Ours: a build that takes kept work from `-cache` gives what a build with no cache gives: the
//! same bytes, the same diagnostics, and the same messages and type table to the code that asks
//! for them.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A metaprogram that prints all that the messages of the workspace it builds hold.
const DUMP: &str = include_str!("cache_reports/dump.jai");

/// What one run of the compiler gave: whether it succeeded, what it printed and the executable.
#[derive(PartialEq)]
struct Built {
    succeeded: bool,
    output: String,
    errors: String,
    executable: Option<Vec<u8>>,
}

/// Runs `jaic` on `source` in `folder` with `args`, over `cache` when there is one. `executable` is the path
/// `args` names for the executable, if any.
fn build(
    source: &Path,
    folder: &Path,
    args: &[&str],
    executable: Option<&Path>,
    cache: Option<&Path>,
) -> Built {
    let mut command = test_support::jaic!();

    command.args(args).arg(source).current_dir(folder);

    if let Some(exe) = executable {
        let _ = std::fs::remove_file(exe);

        command.arg("-exe").arg(exe);
    }

    if let Some(cache) = cache {
        command.arg("-cache").arg(cache);
    }

    let out = command.output().expect("jaic runs");

    Built {
        succeeded: out.status.success(),
        output: String::from_utf8_lossy(&out.stdout).into_owned(),
        errors: String::from_utf8_lossy(&out.stderr).into_owned(),
        executable: executable.and_then(|exe| std::fs::read(exe).ok()),
    }
}

/// The first line the two texts differ in.
fn first_difference(expected: &str, found: &str) -> Option<String> {
    let (mut expected, mut found) = (expected.lines(), found.lines());

    loop {
        match (expected.next(), found.next()) {
            (None, None) => return None,
            (a, b) if a == b => {}
            (a, b) => return Some(format!("{a:?} without a cache, {b:?} with one")),
        }
    }
}

/// Where two executables differ: their sizes, and the first few places with the bytes from there.
fn differing_bytes(expected: &[u8], found: &[u8]) -> String {
    const SHOWN: usize = 24;

    let mut text = format!(
        "the executables differ: {} bytes without a cache, {} with one",
        expected.len(),
        found.len()
    );
    let differ = |at: &usize| expected[*at] != found[*at];
    let common = expected.len().min(found.len());
    let mut at = 0;

    for _ in 0..8 {
        let Some(next) = (at..common).find(differ) else {
            break;
        };
        let line = |bytes: &[u8]| {
            let bytes = &bytes[next..bytes.len().min(next + SHOWN)];

            format!("{bytes:02x?} \"{}\"", bytes.escape_ascii())
        };

        text += &format!(
            "\n  at {next:#x}: {}\n    with one: {}",
            line(expected),
            line(found)
        );
        at = next + SHOWN;
    }

    let count = (0..common).filter(differ).count();

    text + &format!("\n  {count} bytes differ in all")
}

/// How `found` differs from `expected`, which no cache had a part in.
fn difference(expected: &Built, found: &Built) -> Option<String> {
    if expected == found {
        return None;
    }

    first_difference(&expected.output, &found.output)
        .or_else(|| first_difference(&expected.errors, &found.errors))
        .or_else(|| match (&expected.executable, &found.executable) {
            (Some(expected), Some(found)) => Some(differing_bytes(expected, found)),
            (expected, _) => Some(format!(
                "only the build {} a cache wrote an executable",
                if expected.is_some() {
                    "without"
                } else {
                    "with"
                }
            )),
        })
}

/// The output of `source`, which must be the same with no cache, an empty one and a full one.
fn printed_alike(name: &str, source: &str) -> String {
    let dir = test_support::TempDir::new(name);
    let main = dir.path().join("main.jai");
    let cache = dir.path().join("cache");
    let args = ["-check", "-quiet", "-A", "warnings"];

    std::fs::write(&main, source).unwrap();

    let expected = build(&main, dir.path(), &args, None, None);

    assert!(expected.succeeded, "{}", expected.errors);

    for state in ["an empty", "a full", "a full"] {
        let found = build(&main, dir.path(), &args, None, Some(&cache));

        if let Some(difference) = difference(&expected, &found) {
            panic!("{state} cache: {difference}");
        }
    }

    expected.output
}

#[test]
fn typechecked_messages_hold_the_same_items() {
    let output = printed_alike(
        "cache-typechecked",
        r##"#import "Basic";
#import "Compiler";

#run {
    w := compiler_create_workspace("inner");
    options := get_build_options();
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n", w);

    while true {
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;

        if message.kind == .TYPECHECKED {
            checked := cast(*Message_Typechecked) message;
            print("% declarations, % headers, % bodies\n", checked.declarations.count,
                checked.procedure_headers.count, checked.procedure_bodies.count);
            for checked.declarations print("%\n", it.name);
        }
    }

    compiler_end_intercept(w);
}

main :: () {}
"##,
    );

    assert!(output.contains(" declarations, "), "{output}");
}

/// The first `print` makes the compiler take the bodies it needs before the table is listed.
const LISTS_TYPES: &str = r#"
list :: (types: [] *Type_Info) {
    for types {
        name := "";
        if it.type == .STRUCT name = (cast(*Type_Info_Struct) it).name;
        if it.type == .ENUM name = (cast(*Type_Info_Enum) it).name;
        print("% % %\n", it.type, it.runtime_size, name);
    }
}
"#;

#[test]
fn compile_time_code_lists_the_same_types() {
    for table in ["get_type_table()", "get_runtime_info().type_table"] {
        let output = printed_alike(
            "cache-type-table",
            &format!(
                r#"#import "Basic";
#import "Compiler";
{LISTS_TYPES}
#run {{ print("first %\n", 1.5); list({table}); }}
main :: () {{ print("% %\n", 1, 2.5); }}
"#
            ),
        );

        assert!(output.contains("STRUCT "), "{output}");
    }
}

/// A file of the program may be named as the library's own file that names the table and lists
/// nothing.
#[test]
fn a_file_named_like_one_of_the_library_lists_the_same_types() {
    let dir = test_support::TempDir::new("cache-type-table-named");
    let module = dir.path().join("modules/Basic");
    let main = dir.path().join("main.jai");
    let cache = dir.path().join("cache");
    let args = ["-check", "-quiet", "-A", "warnings"];

    std::fs::create_dir_all(&module).unwrap();
    std::fs::write(
        module.join("leak-builder.jai"),
        format!("{LISTS_TYPES}\nlist_all :: () {{ list(get_type_table()); }}\n"),
    )
    .unwrap();
    std::fs::write(
        &main,
        r#"#import "Basic";
#import "Compiler";
#load "modules/Basic/leak-builder.jai";
#run { print("first %\n", 1.5); list_all(); }
main :: () { print("% %\n", 1, 2.5); }
"#,
    )
    .unwrap();

    let expected = build(&main, dir.path(), &args, None, None);

    assert!(expected.output.contains("STRUCT "), "{}", expected.errors);

    for _ in 0..3 {
        let found = build(&main, dir.path(), &args, None, Some(&cache));

        assert_eq!(difference(&expected, &found), None);
    }
}

#[test]
fn a_metaprogram_lists_the_same_types_of_another_workspace() {
    let output = printed_alike(
        "cache-type-table-of",
        &format!(
            r##"#import "Basic";
#import "Compiler";
{LISTS_TYPES}
#run {{
    w := compiler_create_workspace("inner");
    options := get_build_options();
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("#import \"Basic\";\nmain :: () {{ print(\"% %\\n\", 1, 2.5); }}\n", w);

    while true {{
        message := compiler_wait_for_message();
        if message.kind == .COMPLETE break;
    }}

    list(get_type_table(w));
    compiler_end_intercept(w);
}}
main :: () {{}}
"##
        ),
    );

    assert!(output.contains("STRUCT "), "{output}");
}

/// Copies the folder `from` with all in it.
fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir(to).unwrap();

    for entry in std::fs::read_dir(from).unwrap() {
        let (path, to) = {
            let entry = entry.unwrap();

            (entry.path(), to.join(entry.file_name()))
        };

        if path.is_dir() {
            copy_folder(&path, &to);
        } else {
            std::fs::copy(&path, &to).unwrap();
        }
    }
}

/// The examples, and the programs of the specification, copied into `dir`: one of them writes an
/// executable beside itself.
fn programs(dir: &Path) -> Vec<PathBuf> {
    let spec = dir.join("spec");

    copy_folder(&test_support::repo::path("tests/spec"), &spec);

    let entries = |folder: &Path| {
        std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect::<Vec<_>>()
    };
    let mut programs: Vec<PathBuf> = entries(&spec)
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "jai"))
        .chain(
            entries(&test_support::repo::path("examples"))
                .into_iter()
                .map(|folder| folder.join("main.jai"))
                .filter(|main| main.is_file()),
        )
        .collect();

    programs.sort();
    assert!(programs.len() > 100, "{} programs", programs.len());
    programs
}

/// The examples that build only for a phone.
const PHONE_EXAMPLES: [&str; 2] = ["android-hello", "ios-hello"];

/// Calls `compare` for each of [`programs`] with a cache folder they all share and a folder of
/// its own, on as many threads as the machine has. It gives how the program differed.
fn each_program(name: &str, compare: impl Fn(&Path, &Path, &Path) -> Option<String> + Sync) {
    each_program_of(name, (0, 1), compare);
}

/// [`each_program`] for one part of the programs: every `parts`th one, from the one at `part`.
fn each_program_of(
    name: &str,
    (part, parts): (usize, usize),
    compare: impl Fn(&Path, &Path, &Path) -> Option<String> + Sync,
) {
    let dir = test_support::TempDir::new(name);
    let cache = dir.path().join("cache");
    let programs: Vec<PathBuf> = programs(dir.path())
        .into_iter()
        .skip(part)
        .step_by(parts)
        .collect();
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism().map_or(1, usize::from);

    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(program) = programs.get(at) else {
                        break;
                    };
                    let own = dir.path().join(at.to_string());

                    std::fs::create_dir(&own).unwrap();

                    if let Some(difference) = compare(program, &cache, &own) {
                        let mut failures = failures.lock().unwrap();

                        failures.push(format!("{}: {difference}", program.display()));
                    }

                    let _ = std::fs::remove_dir_all(&own);
                }
            });
        }
    });

    let failures = failures.into_inner().unwrap();

    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Each program is built with what the others left in the cache, and again with its own.
#[test]
fn every_program_builds_to_the_same_bytes_from_a_cache() {
    each_program("cache-bytes", |program, cache, own| {
        let exe = own.join(format!("out{}", std::env::consts::EXE_SUFFIX));
        let args = ["-quiet"];
        let expected = build(program, own, &args, Some(&exe), None);
        let phone = program
            .components()
            .any(|part| PHONE_EXAMPLES.iter().any(|name| part.as_os_str() == *name));

        // Another system lacks what a few of them need, which is the same with a cache.
        if cfg!(target_os = "linux") && !phone && expected.executable.is_none() {
            return Some(format!("it does not build: {}", expected.errors));
        }

        let difference = (0..2).find_map(|_| {
            difference(
                &expected,
                &build(program, own, &args, Some(&exe), Some(cache)),
            )
        })?;
        // The cache is not to blame for what two builds without one do not agree on either.
        let again = build(program, own, &args, Some(&exe), None) == expected;

        Some(format!(
            "{difference}\n  two builds without a cache are {}",
            if again {
                "the same"
            } else {
                "different too"
            }
        ))
    });
}

/// A library reaches little of what checking it lowers, and nothing else belongs in it.
#[test]
fn a_library_of_a_build_program_has_the_same_bytes_from_a_cache() {
    let dir = test_support::TempDir::new("cache-library");
    let main = dir.path().join("main.jai");
    let cache = dir.path().join("cache");
    let written = dir.path().join("written");

    std::fs::write(
        &main,
        r##"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("library");
    options := get_build_options(w);
    options.output_type = .DYNAMIC_LIBRARY;
    options.output_executable_name = "library";
    options.output_path = "written";
    set_build_options(options, w);
    add_build_string("#program_export\nanswer :: () -> s32 #c_call { return 42; }\n", w);
}
"##,
    )
    .unwrap();

    let library = |cache: Option<&Path>| {
        let _ = std::fs::remove_dir_all(&written);

        std::fs::create_dir(&written).unwrap();
        let built = build(&main, dir.path(), &["-quiet"], None, cache);

        assert!(built.succeeded, "{}", built.errors);
        std::fs::read_dir(&written)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.extension()
                    .is_some_and(|ext| ext == std::env::consts::DLL_EXTENSION)
            })
            .map(|path| std::fs::read(path).unwrap())
            .expect("a library")
    };
    let expected = library(None);

    for state in ["an empty", "a full"] {
        assert!(library(Some(&cache)) == expected, "{state} cache");
    }
}

/// The programs are checked in this many tests, which run beside each other: one test for all of them
/// outlasts the time a test is given.
const MESSAGE_PARTS: usize = 4;

/// What a metaprogram is told of each program is the same with what the others left in the cache.
fn messages_from_a_cache(part: usize) {
    each_program_of(
        &format!("cache-messages-{part}"),
        (part, MESSAGE_PARTS),
        |program, cache, own| {
            // Its `#run` waits for a child process, and which procedures are reached first, so are
            // reported first, depends on when the child answers.
            if program.ends_with("compile-time-execution.jai") {
                return None;
            }

            let main = own.join("dump.jai");
            let path = jacket_config::slashed(program);

            std::fs::write(&main, format!("{DUMP}\n#run run(\"{path}\");\n")).unwrap();

            let args = ["-check", "-quiet", "-A", "warnings"];
            let expected = build(&main, own, &args, None, None);

            if !expected.output.contains("MSG COMPLETE") {
                return Some(format!("no COMPLETE message: {}", expected.errors));
            }

            difference(&expected, &build(&main, own, &args, None, Some(cache)))
        },
    );
}

#[test]
fn every_program_sends_the_same_messages_from_a_cache_1_of_4() {
    messages_from_a_cache(0);
}

#[test]
fn every_program_sends_the_same_messages_from_a_cache_2_of_4() {
    messages_from_a_cache(1);
}

#[test]
fn every_program_sends_the_same_messages_from_a_cache_3_of_4() {
    messages_from_a_cache(2);
}

#[test]
fn every_program_sends_the_same_messages_from_a_cache_4_of_4() {
    messages_from_a_cache(3);
}
