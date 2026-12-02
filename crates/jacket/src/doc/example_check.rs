//! Testing the examples of a site: every one with a Run button is run before the site is written,
//! the way the browser runs it, so a Run button never opens on an error.
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::test::exec::{Invocation, run_bounded};

/// The most an example may run when it has no `timeout(n)` of its own.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

/// What a Node shard may take beyond its programs' own limits: loading the bundle and starting up.
const SHARD_STARTUP: Duration = Duration::from_secs(60);

/// The Node script that runs programs in the browser bundle, as `run-worker.js` does.
const SCRIPT: &str = include_str!("run_examples.mjs");

/// The editors' language-server code, which the script loads so the marks it reports are the
/// ones the page's own language server would (`site/assets/editor-lsp.mjs`).
const EDITOR_LSP: &str = include_str!("site/assets/editor-lsp.mjs");

#[cfg(test)]
#[path = "example_check_tests.rs"]
mod tests;

/// An example's program, as the Run button would send it.
#[derive(Clone, Debug)]
pub(super) struct Program {
    /// `stdlib/String/module.jai:12`, where its doc comment is.
    pub label: String,
    pub text: String,
    /// Seconds, from `timeout(n)` on the fence.
    pub timeout: Option<u64>,
    /// The program is meant to fail (`compile_fail`, `should_fail`): it passes when it does.
    pub expect_failure: bool,
    /// A page edits it (an editor block), so the language server is asked about its text.
    pub lsp: bool,
}

/// One message of the language server about a program: where it starts (line, character) and
/// ends, its severity (1 error to 4 hint), its text and its notes that have a place (left out
/// of the JSON when there are none). The positions are the server's own, from zero. This is
/// `compact` of `editor-lsp.mjs`, which the page reads back.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(super) struct Mark(
    pub u32,
    pub u32,
    pub u32,
    pub u32,
    pub u8,
    pub String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub Vec<NoteMark>,
);

/// A note of a [`Mark`]: where it starts and ends, its text, and the file it is in.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(super) struct NoteMark(pub u32, pub u32, pub u32, pub u32, pub String, pub String);

/// An inlay hint of the language server: the line and character it stands before, and its text
/// with any padding as spaces.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(super) struct Hint(pub u32, pub u32, pub String);

/// A name the language server knows: its line, character and length, and the highlighter class
/// its semantic token type gives (`ROLES` in `editor-lsp.mjs`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(super) struct Role(pub u32, pub u32, pub u32, pub String);

/// The hover text of every name of a program: each text once, and for each name its line,
/// character, length and the index of its text.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub(super) struct Hovers {
    pub texts: Vec<String>,
    pub at: Vec<(u32, u32, u32, u32)>,
}

/// What a program did: whether it compiled and exited 0, what it printed (or why it was
/// stopped), and what the language server says about its text: messages, inlay hints, names and
/// hovers (`factsOf` in `editor-lsp.mjs`). Only the browser engine asks the server, and only
/// about programs a page edits, so the rest have none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Ran {
    pub ok: bool,
    pub output: String,
    pub marks: Vec<Mark>,
    pub hints: Vec<Hint>,
    pub roles: Vec<Role>,
    pub hovers: Hovers,
}

/// How the programs are run.
pub(super) enum Engine<'a> {
    /// `jaic -interp -os wasm`: no browser bundle or Node needed.
    Interpreter {
        jaic: &'a Path,
        stdlib: &'a Path,
        import_dir: Vec<std::ffi::OsString>,
    },
    /// The bundle's own `engine.mjs` under Node, exactly the compiler the page loads. `modules`
    /// is a library other than the standard library: its `.jai` files are supplied below
    /// `modules/`, where a program's own folder looks for the modules it imports.
    Browser {
        node: PathBuf,
        runtime: &'a Path,
        modules: Option<&'a Path>,
    },
}

pub(super) struct Failure {
    pub label: String,
    pub message: String,
}

fn scratch() -> Result<PathBuf, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "jacket-doc-examples-{}-{nanos}",
        std::process::id()
    ));

    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Runs `programs` and returns the ones that did not do what they meant to, in order.
pub(super) fn run(engine: &Engine, programs: &[Program]) -> Result<Vec<Failure>, String> {
    Ok(failures(programs, &capture(engine, programs)?))
}

/// Runs `programs` and returns what each did, in order.
pub(super) fn capture(engine: &Engine, programs: &[Program]) -> Result<Vec<Ran>, String> {
    let dir = scratch()?;
    let result = match engine {
        Engine::Interpreter {
            jaic,
            stdlib,
            import_dir,
        } => interpreted(jaic, stdlib, import_dir, programs, &dir),
        Engine::Browser {
            node,
            runtime,
            modules,
        } => browser(node, runtime, *modules, programs, &dir, SHARD_STARTUP),
    };
    let _ = std::fs::remove_dir_all(&dir);

    result
}

/// The `.jai` files below `root`, keyed `modules/<path>` as the browser compiler looks for them;
/// folders starting with `.` are skipped.
pub(super) fn module_files(
    root: &Path,
) -> Result<std::collections::BTreeMap<String, String>, String> {
    fn walk(
        dir: &Path,
        prefix: &str,
        found: &mut std::collections::BTreeMap<String, String>,
    ) -> Result<(), String> {
        let entries =
            std::fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;

        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();

            if name.starts_with('.') {
                continue;
            }

            if path.is_dir() {
                walk(&path, &format!("{prefix}{name}/"), found)?;
            } else if name.ends_with(".jai") {
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?;

                found.insert(format!("{prefix}{name}"), text);
            }
        }

        Ok(())
    }

    let mut found = std::collections::BTreeMap::new();

    walk(root, "modules/", &mut found)?;
    Ok(found)
}

/// The programs whose run went another way than they meant: a failure, or a success of one
/// meant to fail.
pub(super) fn failures(programs: &[Program], ran: &[Ran]) -> Vec<Failure> {
    programs
        .iter()
        .zip(ran)
        .filter(|(p, r)| r.ok == p.expect_failure)
        .map(|(p, r)| Failure {
            label: p.label.clone(),
            message: if p.expect_failure {
                "The example is marked to fail, but it ran.".into()
            } else {
                r.output.clone()
            },
        })
        .collect()
}

fn interpreted(
    jaic: &Path,
    stdlib: &Path,
    import_dir: &[std::ffi::OsString],
    programs: &[Program],
    dir: &Path,
) -> Result<Vec<Ran>, String> {
    Ok(crate::parallel::map(
        programs,
        crate::parallel::threads(),
        |i, program| interpret(jaic, stdlib, import_dir, program, dir, i),
    ))
}

/// What the program printed, and whether it ran and exited 0. Each program is `main.jai` in a
/// folder of its own, so its messages name the file the browser names.
fn interpret(
    jaic: &Path,
    stdlib: &Path,
    import_dir: &[std::ffi::OsString],
    program: &Program,
    dir: &Path,
    n: usize,
) -> Ran {
    let failed = |output: String| Ran {
        ok: false,
        output,
        ..Ran::default()
    };
    let folder = dir.join(n.to_string());
    let file = folder.join("main.jai");

    if let Err(e) =
        std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&file, &program.text))
    {
        return failed(format!("cannot write {}: {e}", file.display()));
    }

    let mut args = vec!["main.jai".to_owned()];

    args.extend(["-interp", "-quiet", "-os", "wasm"].map(String::from));
    args.extend(
        import_dir
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned()),
    );
    let invocation = Invocation {
        program: jaic.to_path_buf(),
        args,
        cwd: folder.clone(),
        // Errors as blocks with line numbers and context, as a reader's terminal shows them; the
        // page colours them (`highlight::diagnostic`).
        env: vec![
            (
                jacket_config::env::STDLIB.name.to_string(),
                stdlib.to_string_lossy().into_owned(),
            ),
            (
                jacket_config::env::DIAGNOSTICS.name.to_string(),
                "unicode".to_owned(),
            ),
        ],
        pipe_input: false,
    };
    let limit = program.timeout.map_or(DEFAULT_TIMEOUT, Duration::from_secs);
    let ran = run_bounded(&invocation, Some(limit));
    let _ = std::fs::remove_dir_all(&folder);
    let ran = match ran {
        Ok(ran) => ran,
        Err(e) => return failed(format!("could not run `{}`: {e}", jaic.display())),
    };
    let printed = format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    );

    match ran.status {
        Some(status) if status.success() => Ran {
            ok: true,
            output: printed,
            ..Ran::default()
        },
        Some(status) => failed(if printed.trim().is_empty() {
            format!("The example exited with {status}.")
        } else {
            printed.trim().to_owned()
        }),
        None => failed(format!("Stopped after {} seconds.", limit.as_secs())),
    }
}

/// How long a Node shard may take: its programs' own limits added up, and `startup`.
fn shard_limit<'a>(programs: impl Iterator<Item = &'a Program>, startup: Duration) -> Duration {
    programs.fold(startup, |total, p| {
        total.saturating_add(p.timeout.map_or(DEFAULT_TIMEOUT, Duration::from_secs))
    })
}

fn browser(
    node: &Path,
    runtime: &Path,
    modules: Option<&Path>,
    programs: &[Program],
    dir: &Path,
    startup: Duration,
) -> Result<Vec<Ran>, String> {
    let script = dir.join("run_examples.mjs");
    // Node runs in `dir`, so a relative `--runtime` must be resolved here first.
    let runtime = std::path::absolute(runtime)
        .map_err(|e| format!("cannot resolve {}: {e}", runtime.display()))?;

    std::fs::write(&script, SCRIPT)
        .map_err(|e| format!("cannot write {}: {e}", script.display()))?;
    std::fs::write(dir.join("editor-lsp.mjs"), EDITOR_LSP)
        .map_err(|e| format!("cannot write editor-lsp.mjs: {e}"))?;
    let list = dir.join("programs.json");
    let json: Vec<_> = programs
        .iter()
        .map(|p| {
            // A string, so a limit past what a double holds is still exact.
            let seconds = p.timeout.unwrap_or(DEFAULT_TIMEOUT.as_secs());
            serde_json::json!({ "text": p.text, "timeoutSeconds": seconds.to_string(), "lsp": p.lsp })
        })
        .collect();

    std::fs::write(&list, serde_json::to_vec(&json).map_err(|e| e.to_string())?)
        .map_err(|e| format!("cannot write {}: {e}", list.display()))?;
    let files = dir.join("modules.json");
    let supplied = modules.map(module_files).transpose()?.unwrap_or_default();

    std::fs::write(
        &files,
        serde_json::to_vec(&supplied).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("cannot write {}: {e}", files.display()))?;
    let shards = crate::parallel::threads().min(programs.len().max(1));
    let indices: Vec<usize> = (0..shards).collect();
    let found = crate::parallel::try_map(&indices, shards, |_, &shard| {
        // The script stops each program at its own limit; this stops a shard that hangs outside
        // them (the bundle never loads, the engine never answers).
        let limit = shard_limit(programs.iter().skip(shard).step_by(shards), startup);
        let invocation = Invocation {
            program: node.to_path_buf(),
            args: vec![
                script.to_string_lossy().into_owned(),
                runtime.to_string_lossy().into_owned(),
                list.to_string_lossy().into_owned(),
                shard.to_string(),
                shards.to_string(),
                files.to_string_lossy().into_owned(),
            ],
            cwd: dir.to_path_buf(),
            env: Vec::new(),
            pipe_input: false,
        };
        let output = run_bounded(&invocation, Some(limit))
            .map_err(|e| format!("could not start `{}`: {e}", node.display()))?;

        if output.status.is_none() {
            return Err(format!(
                "the browser compiler did not finish within {} seconds",
                limit.as_secs()
            ));
        }

        let mut seen = 0;
        let mut found = Vec::new();

        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let (Some(i), Some(ok)) = (
                value["i"].as_u64().and_then(|i| usize::try_from(i).ok()),
                value["ok"].as_bool(),
            ) else {
                continue;
            };

            seen += 1;

            if i < programs.len() {
                let text = if ok {
                    &value["output"]
                } else {
                    &value["message"]
                };

                found.push((
                    i,
                    Ran {
                        ok,
                        output: text.as_str().unwrap_or("").to_owned(),
                        marks: serde_json::from_value(value["marks"].clone()).unwrap_or_default(),
                        hints: serde_json::from_value(value["hints"].clone()).unwrap_or_default(),
                        roles: serde_json::from_value(value["roles"].clone()).unwrap_or_default(),
                        hovers: serde_json::from_value(value["hovers"].clone()).unwrap_or_default(),
                    },
                ));
            }
        }

        let expected = (shard..programs.len()).step_by(shards).count();

        if seen < expected {
            return Err(format!(
                "the browser compiler stopped after {seen} of {expected} examples:\n{}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }

        Ok(found)
    })?;
    let mut outcomes = vec![
        Ran {
            ok: false,
            output: "The browser compiler gave no result.".into(),
            ..Ran::default()
        };
        programs.len()
    ];

    for (i, ran) in found.into_iter().flatten() {
        outcomes[i] = ran;
    }

    Ok(outcomes)
}

/// The failures as a report, each with where its example is and what it printed (cut to 15 lines).
pub(super) fn report(failures: &[Failure]) -> String {
    let mut out = String::new();

    for f in failures {
        out.push_str(&format!("{}: example failed\n", f.label));
        let lines: Vec<&str> = f.message.lines().collect();

        for line in lines.iter().take(15) {
            out.push_str(&format!("    {line}\n"));
        }

        if lines.len() > 15 {
            out.push_str(&format!("    ... {} more lines\n", lines.len() - 15));
        }
    }

    out
}

/// The error for `--runtime` with no `node` to run the examples.
pub(super) fn node_missing() -> String {
    format!(
        "{}\nnote: or drop --runtime to test the examples in jaic's interpreter",
        crate::prerequisite::missing(
            &jaic_toolchain::package::Need::Node,
            "node",
            "jacket doc --runtime"
        )
    )
}

/// `--runtime` runs the examples under Node after the site is built: find out before any of that
/// work that `node` is there.
pub(super) fn require_node(args: &super::DocArgs) -> Result<(), String> {
    if args.runtime.is_some() && !args.check && !args.no_test_examples {
        crate::prerequisite::require(
            &jaic_toolchain::package::Need::Node,
            "node",
            "jacket doc --runtime",
        )
        .map_err(|_| node_missing())?;
    }

    Ok(())
}
