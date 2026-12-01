//! The doc examples and golden programs of a library are built as one program, run one case per
//! process, and a case that does not compile is built alone without hiding the others.
#![cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use test_support::TempDir;

// A compiler that reads the doc comments from `DOC_RECORDS` and builds a program from the
// examples it names: an example with `BROKEN` does not compile, one with `FAIL` reports a failed
// check at that line, any other prints its number.
const COMPILER: &str = r#"#!/usr/bin/env python3
import json, os, pathlib, re, sys
args = sys.argv[1:]
with open(os.environ['DOC_LOG'], 'a') as out:
    out.write(json.dumps(args) + '\n')
if '-doc_comments' in args:
    print(open(os.environ['DOC_RECORDS']).read(), end='')
    raise SystemExit(0)
source = pathlib.Path(args[0])
text = source.read_text()
files = {'': source}
for number, name in re.findall(r'ex_(\d+) :: #import,file "([^"]+)"', text):
    files[number] = source.parent / name
behaviours = {}
for number, path in files.items():
    code = path.read_text().splitlines()
    if any('BROKEN' in line for line in code):
        sys.stderr.write(f'{path}:2:1: error: broken\n')
        raise SystemExit(1)
    fail = [i + 1 for i, line in enumerate(code) if 'FAIL' in line]
    said = [line.split('OUT ', 1)[1] for line in code if 'OUT ' in line]
    behaviours[number] = [str(path), fail[0] if fail else 0, said[0] if said else None]
if '-check' in args:
    raise SystemExit(0)
exe = pathlib.Path(args[args.index('-exe') + 1])
exe.write_text('#!/usr/bin/env python3\nimport sys\nb = %r\nimport os\nn = os.environ.get("JACKET_SHARED_CASE") or (sys.argv[1] if len(sys.argv) > 1 else "")\npath, line, said = b[n]\nif line:\n    sys.stderr.write(f"{path}:{line}: boom\\n")\n    raise SystemExit(1)\nimport os.path\nneed = os.environ.get("NEED_LIBRARY")\nif need and not os.path.exists(os.path.join(os.path.dirname(os.path.abspath(sys.argv[0])), need)):\n    sys.stderr.write("missing " + need + "\\n")\n    raise SystemExit(1)\nprint(said or f"ran {n}")\n' % (behaviours,))
exe.chmod(0o755)
with open(os.environ['JAIC_REPORT_EXE'], 'a') as report:
    report.write(str(exe.resolve()) + '\n')
"#;

fn run(mode: &[&str]) -> (Vec<serde_json::Value>, Vec<Vec<String>>, String) {
    let root = TempDir::new("doc-batch");

    std::fs::create_dir_all(root.join("stdlib/prelude")).unwrap();
    std::fs::write(root.join("stdlib/prelude/module.jai"), "").unwrap();
    std::fs::write(root.join("jacket.toml"), "[project]\n").unwrap();
    let module = root.join("module.jai");

    std::fs::write(&module, "// documented\n").unwrap();
    let compiler = root.join("jaic");

    std::fs::write(&compiler, COMPILER).unwrap();
    std::fs::set_permissions(&compiler, std::fs::Permissions::from_mode(0o755)).unwrap();
    let jacket = root.join("jacket");

    std::fs::copy(env!("CARGO_BIN_EXE_jacket"), &jacket).unwrap();
    let fence = |body: &str| format!("```jai\\n{body}\\n```\\n");
    let record = format!(
        "{}\t3\tone\tOne.\\n{}\n{}\t9\ttwo\tTwo.\\n{}\n{}\t15\tthree\tThree.\\n{}\n{}\t21\tfour\tFour.\\n{}\n",
        module.display(),
        fence("x := 1;"),
        module.display(),
        fence("expect(false); // FAIL"),
        module.display(),
        fence("y := 2; // BROKEN"),
        module.display(),
        fence("z := 3;"),
    );

    std::fs::write(root.join("records.tsv"), record).unwrap();
    let log = root.join("args.jsonl");
    let output = Command::new(&jacket)
        .current_dir(&root)
        .args(["test", "--doc", "--format", "json"])
        .args(mode)
        .env("JAIC_STDLIB", root.join("stdlib"))
        .env("DOC_LOG", &log)
        .env("DOC_RECORDS", root.join("records.tsv"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let events = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let invocations = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();

    (
        events,
        invocations,
        format!("{text}\n{}", String::from_utf8_lossy(&output.stderr)),
    )
}

fn event<'a>(events: &'a [serde_json::Value], suffix: &str) -> &'a serde_json::Value {
    events
        .iter()
        .find(|e| {
            e["kind"] == "doc"
                && e["event"] != "started"
                && e["name"].as_str().is_some_and(|n| n.ends_with(suffix))
        })
        .unwrap_or_else(|| panic!("no result for {suffix}: {events:?}"))
}

#[test]
fn examples_share_one_build_and_a_broken_one_is_built_alone() {
    let (events, invocations, text) = run(&[]);

    assert_eq!(event(&events, ".one#1")["event"], "passed", "{text}");
    assert_eq!(event(&events, ".four#1")["event"], "passed", "{text}");
    assert_eq!(event(&events, ".two#1")["event"], "failed", "{text}");
    assert_eq!(event(&events, ".three#1")["event"], "failed", "{text}");
    let failure = &event(&events, ".two#1")["failures"][0];

    assert_eq!(failure["line"], 11, "{text}");
    assert!(failure["file"].as_str().unwrap().ends_with("module.jai"));
    assert!(text.contains("broken"), "compile error: {text}");

    let builds: Vec<&Vec<String>> = invocations
        .iter()
        .filter(|args| args.iter().any(|a| a == "-exe"))
        .collect();
    let together = builds
        .iter()
        .filter(|args| args[0].contains("/batch-"))
        .count();
    let alone = builds
        .iter()
        .filter(|args| args[0].ends_with("doc.jai"))
        .count();

    // The batch that fails once without `three`, then `three` by itself: not one build each.
    assert_eq!(together, 2, "{invocations:?}");
    assert_eq!(alone, 1, "{invocations:?}");
}

#[test]
fn checked_examples_are_type_checked_in_one_compile() {
    let (events, invocations, text) = run(&["--check-only"]);

    assert_eq!(event(&events, ".one#1")["event"], "passed", "{text}");
    assert_eq!(event(&events, ".two#1")["event"], "passed", "{text}");
    assert_eq!(event(&events, ".three#1")["event"], "failed", "{text}");
    assert!(
        invocations
            .iter()
            .all(|args| !args.iter().any(|a| a == "-exe")),
        "{invocations:?}"
    );
    let together = invocations
        .iter()
        .filter(|args| args[0].contains("/batch-"))
        .count();

    assert_eq!(together, 2, "{invocations:?}");
}

#[test]
fn golden_programs_share_one_build_and_each_checks_its_own_output() {
    let root = TempDir::new("golden-batch");

    std::fs::create_dir_all(root.join("tests")).unwrap();
    std::fs::create_dir_all(root.join("stdlib/prelude")).unwrap();
    std::fs::write(root.join("stdlib/prelude/module.jai"), "").unwrap();
    std::fs::write(root.join("jacket.toml"), "[project]\n").unwrap();

    for (name, out) in [
        ("a", "alpha"),
        ("b", "beta"),
        ("c", "gamma"),
        ("d", "delta"),
    ] {
        let broken = if name == "c" {
            "// BROKEN\n"
        } else {
            ""
        };

        std::fs::write(
            root.join(format!("tests/{name}.jai")),
            format!("{broken}main :: () {{}} // OUT {out}\n"),
        )
        .unwrap();
        let want = if name == "b" {
            "wrong"
        } else {
            out
        };

        std::fs::write(
            root.join(format!("tests/{name}.stdout")),
            format!("{want}\n"),
        )
        .unwrap();
    }

    let compiler = root.join("jaic");

    std::fs::write(&compiler, COMPILER).unwrap();
    std::fs::set_permissions(&compiler, std::fs::Permissions::from_mode(0o755)).unwrap();
    let jacket = root.join("jacket");

    std::fs::copy(env!("CARGO_BIN_EXE_jacket"), &jacket).unwrap();
    let log = root.join("args.jsonl");
    let libraries = root.join("libraries");

    std::fs::create_dir_all(&libraries).unwrap();
    std::fs::write(libraries.join("driver.dll"), "").unwrap();
    let output = Command::new(&jacket)
        .current_dir(&root)
        .args(["test", "--no-doc", "--format", "json"])
        .env("JACKET_TEST_DLLS", &libraries)
        .env("NEED_LIBRARY", "driver.dll")
        .env("JAIC_STDLIB", root.join("stdlib"))
        .env("DOC_LOG", &log)
        .env("DOC_RECORDS", root.join("none.tsv"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    let events: Vec<serde_json::Value> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let status = |name: &str| {
        events
            .iter()
            .find(|e| e["kind"] == "golden" && e["event"] != "started" && e["name"] == name)
            .map(|e| e["event"].clone())
    };

    // Each runs from a link of the shared program with the libraries staged beside it.
    assert_eq!(status("a"), Some("passed".into()), "{text}");
    assert_eq!(status("d"), Some("passed".into()), "{text}");
    assert_eq!(status("b"), Some("failed".into()), "{text}");
    // Built alone, it does not compile.
    assert_eq!(status("c"), Some("failed".into()), "{text}");

    let invocations: Vec<Vec<String>> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let builds = |suffix: &str| {
        invocations
            .iter()
            .filter(|args| args.iter().any(|a| a == "-exe") && args[0].ends_with(suffix))
            .count()
    };

    assert_eq!(builds(".jai") - builds("c.jai"), 2, "{invocations:?}");
    assert_eq!(builds("c.jai"), 1, "{invocations:?}");
    assert_eq!(
        invocations
            .iter()
            .filter(|args| args[0].ends_with("a.jai") || args[0].ends_with("d.jai"))
            .count(),
        0,
        "{invocations:?}"
    );
}
