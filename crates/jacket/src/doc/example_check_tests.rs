//! The Node runner, against a stand-in browser bundle.
use std::process::Command;

use test_support::TempDir;

use super::*;

/// A browser bundle whose compiler spins for a few seconds on `spin` and fails on `fail`. `None`
/// (the test is skipped, with a note) when this host has no Node.
fn runtime() -> Option<TempDir> {
    test_support::toolchain::optional("node")?;
    let version = Command::new("node")
        .arg("--version")
        .output()
        .expect("these tests run the Node runner: install Node");

    assert!(version.status.success(), "`node --version` failed");
    let dir = TempDir::new("doc-example-runtime");

    std::fs::write(dir.join("jai_wasm.wasm"), b"fixture").unwrap();
    std::fs::write(
        dir.join("engine.mjs"),
        "export async function createEngine(_, { library } = {}) {
  let last = '';
  return { play(files) {
    const text = files['main.jai'];
    if (text === 'spin') {
      const end = Date.now() + 3000;
      while (Date.now() < end) {}
      return { exitCode: 0 };
    }
    if (text === 'fail') return { exitCode: 1, stderr: 'it failed' };
    if (text === 'hello') return { exitCode: 0, stdout: 'hi\\n' };
    if (text === 'needs util') {
      const util = files['modules/Util/module.jai'];
      return util === 'answer :: 42;\\n' && !('modules/Util/notes.txt' in files)
        ? { exitCode: 0 }
        : { exitCode: 1, stderr: 'Util was not supplied' };
    }
    return { exitCode: 0 };
  },
  // A language server that finds `bad` in a program, as the page's would.
  lsp(message) {
    if (message.method === 'initialize')
      return [{ id: message.id, result: { capabilities: {
        semanticTokensProvider: { legend: { tokenTypes: ['operator', 'variable', 'function'] } },
      } } }];
    // `x := f();` has a hint after `x`, a variable `x` and a procedure `f`, each with a hover.
    if (message.method.startsWith('textDocument/') && last !== 'x := f();' &&
        ['inlayHint', 'semanticTokens/full', 'hover'].includes(message.method.slice(13)))
      return [{ id: message.id, result: null }];
    if (message.method === 'textDocument/inlayHint')
      return [{ id: message.id, result: [{ position: { line: 0, character: 1 }, label: ': int', paddingLeft: false }] }];
    if (message.method === 'textDocument/semanticTokens/full')
      return [{ id: message.id, result: { data: [0, 0, 1, 1, 0, 0, 2, 2, 0, 0, 0, 3, 1, 2, 0] } }];
    if (message.method === 'textDocument/hover') {
      const at = message.params.position.character;
      const value = at === 0 ? 'x: int' : at === 5 ? 'f :: () -> int' : '';
      return [{ id: message.id, result: value ? { contents: { kind: 'markdown', value } } : null }];
    }
    const doc = message.params && message.params.textDocument;
    if (message.method !== 'textDocument/didOpen' && message.method !== 'textDocument/didChange')
      return [];
    const text = doc.text ?? message.params.contentChanges[0].text;
    last = text;
    const at = text === 'needs util' && !library?.['modules/Util/module.jai'] ? 0 : text.indexOf('bad');
    const span = (from, length) => ({ start: { line: 0, character: from }, end: { line: 0, character: from + length } });
    // `call` is a note of the error, also published as a hint at its place.
    const call = text.indexOf('call');
    const notes = call < 0 ? [] : [{ location: { uri: doc.uri, range: span(call, 4) }, message: 'called here' }];
    const diagnostics = at < 0 ? [] : [{
      range: span(at, 3),
      severity: 1,
      message: 'it is bad',
      ...(notes.length ? { relatedInformation: notes } : {}),
    }, ...(call < 0 ? [] : [{
      range: span(call, 4),
      severity: 4,
      message: 'called here\\nerror: it is bad',
      data: { related: true },
    }])];
    return [{ method: 'textDocument/publishDiagnostics', params: { uri: doc.uri, version: doc.version, diagnostics } }];
  } };
}",
    )
    .unwrap();
    Some(dir)
}

fn program(label: &str, text: &str, timeout: Option<u64>) -> Program {
    Program {
        label: label.into(),
        text: text.into(),
        timeout,
        expect_failure: false,
        lsp: true,
    }
}

fn run_in(runtime: &TempDir, programs: &[Program]) -> Vec<Failure> {
    run(
        &Engine::Browser {
            node: "node".into(),
            runtime,
            modules: None,
        },
        programs,
    )
    .unwrap()
}

#[test]
fn an_example_in_the_browser_is_stopped_at_its_own_timeout() {
    let Some(runtime) = runtime() else {
        return;
    };
    let programs = [
        program("spins", "spin", Some(1)),
        program("after", "fail", Some(30)),
    ];
    let failures = run_in(&runtime, &programs);
    let labels: Vec<_> = failures.iter().map(|f| f.label.as_str()).collect();

    assert_eq!(labels, ["spins", "after"]);
    assert_eq!(failures[0].message, "Stopped after 1s.");
    assert_eq!(failures[1].message, "it failed");
}

/// Removes a folder made below the working directory when the test ends.
struct LocalDir(std::path::PathBuf);

impl Drop for LocalDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_relative_runtime_folder_is_found_from_the_working_directory() {
    let Some(bundle) = runtime() else {
        return;
    };
    let relative = std::path::PathBuf::from(format!("doc-runtime-test-{}", std::process::id()));
    let _local = LocalDir(relative.clone());

    std::fs::create_dir(&relative).unwrap();

    for file in ["engine.mjs", "jai_wasm.wasm"] {
        std::fs::copy(bundle.join(file), relative.join(file)).unwrap();
    }

    let failures = run(
        &Engine::Browser {
            node: "node".into(),
            runtime: &relative,
            modules: None,
        },
        &[program("fails", "fail", None)],
    )
    .unwrap();

    assert_eq!(failures[0].message, "it failed");
}

#[test]
fn the_modules_of_a_library_are_supplied_to_the_browser_compiler() {
    let Some(runtime) = runtime() else {
        return;
    };
    let library = TempDir::new("doc-example-library");

    std::fs::create_dir_all(library.join("Util")).unwrap();
    std::fs::create_dir_all(library.join(".hidden")).unwrap();
    std::fs::write(library.join("Util/module.jai"), "answer :: 42;\n").unwrap();
    std::fs::write(library.join("Util/notes.txt"), "not source").unwrap();
    std::fs::write(library.join(".hidden/module.jai"), "skipped :: 0;\n").unwrap();
    let programs = [program("uses Util", "needs util", None)];
    let run_with = |modules| {
        run(
            &Engine::Browser {
                node: "node".into(),
                runtime: &runtime,
                modules,
            },
            &programs,
        )
        .unwrap()
    };

    assert!(run_with(Some(&library)).is_empty());
    assert_eq!(run_with(None)[0].message, "Util was not supplied");
}

#[test]
fn module_files_are_the_jai_sources_below_a_library_without_hidden_folders() {
    let library = TempDir::new("doc-example-module-files");

    std::fs::create_dir_all(library.join("A/internal")).unwrap();
    std::fs::create_dir_all(library.join(".git")).unwrap();
    std::fs::write(library.join("A/module.jai"), "a :: 1;").unwrap();
    std::fs::write(library.join("A/internal/x.jai"), "x :: 1;").unwrap();
    std::fs::write(library.join("A/readme.md"), "text").unwrap();
    std::fs::write(library.join(".git/y.jai"), "y :: 1;").unwrap();
    let files = module_files(&library).unwrap();

    assert_eq!(
        files.keys().map(String::as_str).collect::<Vec<_>>(),
        ["modules/A/internal/x.jai", "modules/A/module.jai"]
    );
}

#[test]
fn an_example_without_a_timeout_gets_the_default() {
    let Some(runtime) = runtime() else {
        return;
    };

    assert!(run_in(&runtime, &[program("slow", "spin", None)]).is_empty());
}

#[cfg(unix)]
#[test]
fn a_shard_that_hangs_outside_its_programs_is_stopped() {
    let Some(runtime) = runtime() else {
        return;
    };
    let work = TempDir::new("doc-example-work");
    // A `node` that never answers: the bound is the programs' limits and one second.
    let node = work.join("node");

    test_support::program::write(&node, "#!/bin/sh\nexec sleep 30\n");
    let error = browser(
        &node,
        &runtime,
        None,
        &[program("never", "ok", Some(1))],
        &work,
        Duration::from_secs(1),
    );

    assert_eq!(
        error.err().as_deref(),
        Some("the browser compiler did not finish within 2 seconds")
    );
}

#[test]
fn a_run_keeps_what_each_program_printed_and_a_failure_meant_to_happen_passes() {
    let Some(runtime) = runtime() else {
        return;
    };
    let engine = Engine::Browser {
        node: "node".into(),
        runtime: &runtime,
        modules: None,
    };
    let meant = Program {
        expect_failure: true,
        ..program("meant", "fail", None)
    };
    let programs = [program("prints", "hello", None), meant.clone()];
    let ran = capture(&engine, &programs).unwrap();

    assert_eq!(
        ran[0],
        Ran {
            ok: true,
            output: "hi\n".into(),
            ..Ran::default()
        }
    );
    assert_eq!(
        ran[1],
        Ran {
            ok: false,
            output: "it failed".into(),
            ..Ran::default()
        }
    );
    assert!(failures(&programs, &ran).is_empty());
    let wrong = [Program {
        expect_failure: true,
        ..program("ran anyway", "hello", None)
    }];
    let failed = run(&engine, &wrong).unwrap();

    assert_eq!(
        failed[0].message,
        "The example is marked to fail, but it ran."
    );
}

#[test]
fn a_shard_may_take_its_programs_limits_and_the_startup() {
    let programs = [program("a", "", Some(5)), program("b", "", None)];

    assert_eq!(
        shard_limit(programs.iter(), Duration::from_secs(10)),
        Duration::from_secs(10 + 5) + DEFAULT_TIMEOUT
    );
}

#[test]
fn a_run_keeps_what_the_language_server_says_about_each_program() {
    let Some(runtime) = runtime() else {
        return;
    };
    let engine = Engine::Browser {
        node: "node".into(),
        runtime: &runtime,
        modules: None,
    };
    let programs = [
        program("fine", "hello", None),
        program("flawed", "x := bad;", None),
        // The server answers only for text that changed; the same text gets the same marks.
        program("again", "x := bad;", None),
        program("then fine", "ok", None),
        program("with a note", "x := bad; call", None),
    ];
    let ran = capture(&engine, &programs).unwrap();
    let flaw = Mark(0, 5, 0, 8, 1, "it is bad".into(), vec![]);

    assert_eq!(ran[0].marks, vec![]);
    assert_eq!(ran[1].marks, vec![flaw.clone()]);
    assert_eq!(ran[2].marks, vec![flaw]);
    assert_eq!(ran[3].marks, vec![]);
    // The note travels with its message; the hint at its place is left out.
    assert_eq!(
        ran[4].marks,
        vec![Mark(
            0,
            5,
            0,
            8,
            1,
            "it is bad".into(),
            vec![NoteMark(
                0,
                10,
                0,
                14,
                "called here".into(),
                "main.jai".into()
            )]
        )]
    );
}

#[test]
fn a_run_keeps_the_hints_names_and_hovers_of_a_program_the_page_edits() {
    let Some(runtime) = runtime() else {
        return;
    };
    let engine = Engine::Browser {
        node: "node".into(),
        runtime: &runtime,
        modules: None,
    };
    let quiet = Program {
        lsp: false,
        ..program("api example", "x := bad;", None)
    };
    let ran = capture(&engine, &[program("editor", "x := f();", None), quiet]).unwrap();

    assert_eq!(ran[0].hints, vec![Hint(0, 1, ": int".into())]);
    assert_eq!(
        ran[0].roles,
        vec![Role(0, 0, 1, "v".into()), Role(0, 5, 1, "f".into())]
    );
    assert_eq!(ran[0].hovers.texts, vec!["x: int", "f :: () -> int"]);
    assert_eq!(ran[0].hovers.at, vec![(0, 0, 1, 0), (0, 5, 1, 1)]);
    // A program no page edits is not shown to the server at all.
    assert_eq!(ran[1].marks, vec![]);
    assert!(ran[1].hovers.texts.is_empty());
}

#[test]
fn a_library_site_has_marks_from_a_server_that_was_given_its_modules() {
    let Some(runtime) = runtime() else {
        return;
    };
    let library = TempDir::new("doc-example-marks-library");

    std::fs::create_dir_all(library.join("Util")).unwrap();
    std::fs::write(library.join("Util/module.jai"), "answer :: 42;\n").unwrap();
    let engine = Engine::Browser {
        node: "node".into(),
        runtime: &runtime,
        modules: Some(&library),
    };
    let programs = [
        program("flawed", "x := bad;", None),
        program("importing", "needs util", None),
    ];
    let ran = capture(&engine, &programs).unwrap();

    assert_eq!(ran[0].marks.len(), 1);
    assert!(ran[1].marks.is_empty(), "{:?}", ran[1].marks);
}
