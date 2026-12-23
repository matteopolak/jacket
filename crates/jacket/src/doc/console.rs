//! `console` code blocks in the guides: commands and what they print, checked by running them.
//!
//! A block is lines that start with `$ ` (a command) and the lines after each (its output):
//!
//! ````text
//! ```console cwd=../examples/calc-library/calc
//! $ jacket test
//!     Starting 4 tests
//! ```
//! ````
//!
//! `jacket doc` runs every command in the block's folder (`cwd=`, from the guide's folder; the
//! guide's own folder without it) and fails when the output differs from the block. The markdown
//! holds the text alone; the colours the commands printed are kept beside the guide in
//! `<guide>.console.json`, which the site renders them from. `--accept` writes both.
//!
//! A command that fails (a non-zero exit, or a `failed` verdict) is an error in the guide, and so
//! is output with a warning, since a guide shows what works. A block that shows a failure on
//! purpose says `fails`, and one that shows a warning says `warns`; each must then show one.
//!
//! A `cache` block is run only when its capture is missing or no longer matches its text, for
//! commands whose output depends on the machine (timings, installed cross tools).

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use jaic::fxhash::HashMap;
use serde::{Deserialize, Serialize};

use super::world;
use crate::markup::escape;

#[cfg(test)]
#[path = "console_tests.rs"]
mod tests;

/// One command of a block and the lines it printed, without the line break after the last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Run {
    pub command: String,
    pub output: String,
}

/// A `console` fence.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Block {
    /// The opening fence's line, from 1.
    pub line: usize,
    /// The folder the commands run in, from the guide's folder.
    pub cwd: Option<String>,
    /// Whether a capture that matches the text stands for running the commands.
    pub cache: bool,
    /// Whether the block shows a failing command on purpose.
    pub fails: bool,
    /// Whether the block shows a warning on purpose.
    pub warns: bool,
    /// The folder of offline repositories the commands run against (see [`world`]), from the
    /// guide's folder.
    pub world: Option<String>,
    /// Files placed in the block's folder for its commands and removed afterwards: each is a
    /// source from the guide's folder and a destination from the block's folder (`seed=FROM:TO`).
    pub seed: Vec<(String, String)>,
    /// The name of the image the capture is also written as, beside the guide (`name.svg`).
    pub svg: Option<String>,
    /// The text between the fences, in the markdown.
    pub body: Range<usize>,
    pub runs: Vec<Run>,
}

/// What the commands printed, colours and all: one list of runs per block, in order.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Capture {
    blocks: Vec<Vec<Run>>,
}

/// The programs a block may run.
pub(super) struct Tools<'a> {
    pub jacket: &'a Path,
    pub jaic: &'a Path,
}

/// The tools `jacket` starts from the folder it is in: they are placed beside it too.
const HELPERS: [&str; 3] = ["jailint", "jailsp", "jaifmt"];

/// The programs laid out as an installation has them: `jacket`, `jaic`, the shared libraries
/// beside them and `stdlib/` in one folder, with no `JAIC_STDLIB`. What a block prints there is
/// what a user of an installed jacket sees: the toolchain does not look like a checkout's.
/// The folder is removed when this drops.
pub(super) struct Installed {
    dir: PathBuf,
    pub jacket: PathBuf,
    pub jaic: PathBuf,
}

impl Installed {
    /// Places `jacket` and `jaic` (and the shared libraries beside `jacket`) and a link to
    /// `stdlib` in a new folder.
    pub(super) fn stage(jacket: &Path, jaic: &Path, stdlib: &Path) -> Result<Installed, String> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

        let dir = std::env::temp_dir().join(format!(
            "jacket-doc-install-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let name_in = |dir: &Path, source: &Path| -> Result<PathBuf, String> {
            let name = source
                .file_name()
                .ok_or_else(|| format!("{} has no file name", source.display()))?;

            Ok(dir.join(name))
        };

        std::fs::create_dir_all(&dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;

        // Made first, so a failure below still removes the folder.
        let installed = Installed {
            jacket: name_in(&dir, jacket)?,
            jaic: name_in(&dir, jaic)?,
            dir,
        };
        let staged = |source: &Path| name_in(&installed.dir, source);
        let libraries = jacket
            .parent()
            .into_iter()
            .flat_map(|folder| std::fs::read_dir(folder).into_iter().flatten().flatten())
            .map(|entry| entry.path())
            .filter(|path| {
                let stem = path.file_stem().and_then(|name| name.to_str());
                let extension = path.extension().and_then(|e| e.to_str());

                // The shared libraries, and the tools `jacket` starts from its own folder.
                matches!(extension, Some("so" | "dylib" | "dll"))
                    || (stem.is_some_and(|name| HELPERS.contains(&name))
                        && matches!(extension, None | Some("exe")))
            });

        for source in [jacket.to_path_buf(), jaic.to_path_buf()]
            .into_iter()
            .chain(libraries)
        {
            link(&source, &staged(&source)?)?;
        }

        let stdlib = std::path::absolute(stdlib)
            .map_err(|e| format!("cannot find {}: {e}", stdlib.display()))?;

        link_directory(&stdlib, &installed.dir.join("stdlib"))?;
        Ok(installed)
    }

    pub(super) fn tools(&self) -> Tools<'_> {
        Tools {
            jacket: &self.jacket,
            jaic: &self.jaic,
        }
    }
}

impl Drop for Installed {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `to` is the file `from`: a hard link, or a copy across file systems. Not a symbolic link:
/// a program that resolves links to find the programs beside it would leave the folder.
fn link(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::hard_link(from, to)
        .or_else(|_| std::fs::copy(from, to).map(|_| ()))
        .map_err(|e| format!("cannot place {} as {}: {e}", from.display(), to.display()))
}

/// `to` is the folder `from`.
fn link_directory(from: &Path, to: &Path) -> Result<(), String> {
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(from, to);
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_dir(from, to);

    linked.map_err(|e| format!("cannot link {} as {}: {e}", from.display(), to.display()))
}

/// `text` without its colour codes.
fn strip_escapes(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();

    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // `ESC [ ... letter`.
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }

    out
}

/// A capture of `jacket` saying that a tool it starts is not installed is an error naming how to
/// build the tool, not something to write into a guide.
fn reject_missing_tool(command: &str, output: &str) -> Result<(), String> {
    for tool in crate::tools::ALL {
        if output.contains(&format!("`{tool}` is not installed")) {
            let how = if tool == crate::tools::JAIFMT {
                "`jaic jaifmt/main.jai -O2 -exe <the folder that holds jacket>/jaifmt`".to_string()
            } else {
                format!("`cargo build --release -p {tool}` in the target folder of this `jacket`")
            };

            return Err(format!(
                "`{command}` needs `{tool}`, which is not beside this jacket; build it first: {how}"
            ));
        }
    }

    Ok(())
}

/// What a capture must not show: a toolchain row that tells the reader this was not an installed
/// jacket. Such output means the commands ran against a checkout, so it is an error and not
/// written into a guide.
fn reject_checkout_toolchain(command: &str, output: &str) -> Result<(), String> {
    for line in output.lines() {
        let plain = strip_escapes(line);
        let row = plain.trim_start();

        if row.starts_with("toolchain")
            && ["stdlib from checkout", "custom stdlib", "development build"]
                .iter()
                .any(|marker| row.contains(marker))
        {
            return Err(format!(
                "`{command}` printed `{}`: a capture shows an installed jacket, so its commands must not run against a checkout",
                row.trim_end()
            ));
        }
    }

    Ok(())
}

/// The `console` fences of `md`, parsed. A fence that does not start with a command, or has a
/// setting other than `cwd=` and `cache`, is an error.
pub(super) fn blocks(md: &str) -> Result<Vec<Block>, String> {
    use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_GFM;
    let mut out = Vec::new();
    // The open fence as a block with no runs yet, and its text so far.
    let mut open: Option<(Block, Option<Range<usize>>)> = None;

    for (event, range) in Parser::new_ext(md, options).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let mut words = info.split([' ', ',']).filter(|w| !w.is_empty());

                if words.next() != Some("console") {
                    continue;
                }

                let line = md[..range.start].matches('\n').count() + 1;
                let mut cwd = None;
                let mut cache = false;
                let mut fails = false;
                let mut warns = false;
                let mut world = None;
                let mut seed = Vec::new();
                let mut svg = None;

                for word in words {
                    match word.split_once('=') {
                        Some(("cwd", dir)) => cwd = Some(dir.to_owned()),
                        Some(("world", dir)) => world = Some(dir.to_owned()),
                        Some(("seed", pair)) => {
                            let Some((from, to)) = pair
                                .split_once(':')
                                .filter(|(f, t)| !f.is_empty() && !t.is_empty())
                            else {
                                return Err(format!(
                                    "line {line}: a seed is `seed=FROM:TO`, not `{word}`"
                                ));
                            };

                            seed.push((from.to_owned(), to.to_owned()));
                        }
                        Some(("svg", name)) => svg = Some(name.to_owned()),
                        None if word == "cache" => cache = true,
                        None if word == "fails" => fails = true,
                        None if word == "warns" => warns = true,
                        _ => {
                            return Err(format!(
                                "line {line}: unknown console setting `{word}`; the settings are `cwd=FOLDER`, `world=FOLDER`, `seed=FROM:TO`, `svg=NAME`, `fails`, `warns` and `cache`"
                            ));
                        }
                    }
                }

                let block = Block {
                    line,
                    cwd,
                    cache,
                    fails,
                    warns,
                    world,
                    seed,
                    svg,
                    body: 0..0,
                    runs: Vec::new(),
                };

                open = Some((block, None));
            }
            Event::Text(_) => {
                if let Some((_, body)) = &mut open {
                    let start = body.as_ref().map_or(range.start, |b| b.start);

                    *body = Some(start..range.end);
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                let Some((mut block, body)) = open.take() else {
                    continue;
                };

                block.body = body.unwrap_or(range.start..range.start);
                block.runs = runs(&md[block.body.clone()])
                    .map_err(|e| format!("line {}: {e}", block.line))?;
                out.push(block);
            }
            _ => {}
        }
    }

    Ok(out)
}

/// A block's text as commands and their output.
fn runs(text: &str) -> Result<Vec<Run>, String> {
    let mut runs: Vec<Run> = Vec::new();
    let mut lines: Vec<Vec<&str>> = Vec::new();

    for line in text.lines() {
        if let Some(command) = line.strip_prefix("$ ") {
            runs.push(Run {
                command: command.trim().to_owned(),
                output: String::new(),
            });
            lines.push(Vec::new());
        } else if let Some(last) = lines.last_mut() {
            last.push(line);
        } else {
            return Err(
                "a console block starts with a command: a line that starts with `$ `".into(),
            );
        }
    }

    if runs.is_empty() {
        return Err("a console block needs a command: a line that starts with `$ `".into());
    }

    for (run, lines) in runs.iter_mut().zip(lines) {
        run.output = trim_end_lines(&lines.join("\n"));
    }

    Ok(runs)
}

/// `text` without the blank lines at its end.
fn trim_end_lines(text: &str) -> String {
    let mut lines: Vec<&str> = text.lines().collect();

    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }

    lines.join("\n")
}

/// The text of a block that holds `runs`, as it goes between the fences.
fn body(runs: &[Run]) -> String {
    let mut out = String::new();

    for run in runs {
        out.push_str("$ ");
        out.push_str(&run.command);
        out.push('\n');

        if !run.output.is_empty() {
            out.push_str(&run.output);
            out.push('\n');
        }
    }

    out
}

/// `text` without its terminal escape sequences (`ESC [ ... letter`).
pub(super) fn strip(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();

    while let Some(c) = chars.next() {
        if c == '\x1b' {
            let mut rest = chars.clone();

            if rest.next() == Some('[') {
                for c in rest.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }

                chars = rest;

                continue;
            }
        }

        out.push(c);
    }

    out
}

static HEADER: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| {
    regex_lite::Regex::new(r"^((?:\x{276f}|>) [^ ]+)  .*$").expect("valid pattern")
});

static PHASE: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| {
    regex_lite::Regex::new(
        r"^  (?:toolchain |(?: {2,})?[A-Za-z][A-Za-z0-9 _.-]*? {2,}[0-9.]+ m?s +<?[0-9]+%)",
    )
    .expect("valid pattern")
});

/// `text` with each run of `jacket test` result rows (`  + name   12 ms`) sorted: tests run at
/// once and their rows come in the order they finish, which differs from run to run.
fn settled(text: &str) -> String {
    static ROW: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| {
        regex_lite::Regex::new(r"^  \S (.*?) +[0-9]+(\.[0-9]+)? (ms|s)\b").expect("valid pattern")
    });

    let name = |line: &str| ROW.captures(&strip(line)).map(|row| row[1].to_string());
    let mut lines: Vec<&str> = text.lines().collect();

    for run in lines.chunk_by_mut(|a, b| name(a).is_some() && name(b).is_some()) {
        run.sort_by_cached_key(|line| name(line));
    }

    lines.join("\n")
}

/// What two outputs are compared as: line breaks as `\n`, no spaces at line ends, and times
/// (`12 ms`, `0.31 s`) as `[time]`, since they differ from run to run, as does the order of the
/// rows [`settled`] sorts. A status header keeps
/// only its name (`> hello  [machine]`): the rest names the target and versions of the machine
/// that ran it. The rows of a build's phases (`front end`, `codegen`, `link`, a group's row such
/// as `build.jai` or `hello`, and the rows under them) and its `toolchain` row are left out, since which of them show depends on how long
/// each took. The `slowest:` list `jacket test` prints for tests over a second is left out for
/// the same reason.
pub(super) fn normal(text: &str) -> String {
    static TIME: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| {
        regex_lite::Regex::new(r"\b[0-9]+(\.[0-9]+)? (ms|s)\b").expect("valid pattern")
    });

    static SLOW: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| {
        regex_lite::Regex::new(r"^ +[0-9]+\.[0-9]+s ").expect("valid pattern")
    });

    let text = settled(&text.replace("\r\n", "\n"));
    let mut in_slowest = false;
    let lines: Vec<String> = text
        .lines()
        .filter(|l| {
            in_slowest = if *l == "slowest:" {
                true
            } else {
                in_slowest && SLOW.is_match(l)
            };
            !in_slowest && !PHASE.is_match(l)
        })
        .map(|l| {
            let l = HEADER.replace(l.trim_end(), "${1}  [machine]");

            current(&TIME.replace_all(&l, "[time]"))
        })
        .collect();

    trim_end_lines(&lines.join("\n"))
}

/// `command` split into words the way a shell would: spaces separate them, and `'...'` or
/// `"..."` keep spaces in one. No variables, globs or pipes.
pub(super) fn words(command: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut chars = command.chars();

    while let Some(c) = chars.next() {
        match c {
            '\'' | '"' => {
                started = true;

                loop {
                    match chars.next() {
                        Some(q) if q == c => break,
                        Some(other) => word.push(other),
                        None => return Err(format!("`{command}` has an unclosed {c}")),
                    }
                }
            }
            c if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            '|' | '>' | '<' | '&' | ';' | '$' | '*' | '`' => {
                return Err(format!(
                    "`{command}` uses `{c}`; console commands run without a shell"
                ));
            }
            c => {
                started = true;
                word.push(c);
            }
        }
    }

    if started {
        out.push(word);
    }

    Ok(out)
}

/// The files below `dir` and what they hold.
fn files(dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, String> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) -> Result<(), String> {
        let entries =
            std::fs::read_dir(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;

        for entry in entries.flatten() {
            let path = entry.path();

            if path.is_dir() {
                walk(&path, out)?;
            } else {
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?;

                out.insert(path, bytes);
            }
        }

        Ok(())
    }

    let mut out = BTreeMap::new();

    walk(dir, &mut out)?;
    Ok(out)
}

/// The folders below `dir`.
fn folders(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();

        if path.is_dir() {
            out.push(path.clone());
            folders(&path, out);
        }
    }
}

/// The search path for a command: the folder of `jacket` first, so a program the command runs
/// (a build program that calls `jacket test`) starts the same `jacket`.
fn path_with(jacket: &Path) -> std::ffi::OsString {
    let mut folders: Vec<PathBuf> = jacket.parent().map(Path::to_path_buf).into_iter().collect();

    folders.extend(std::env::split_paths(
        &jacket_config::env::PATH.os().unwrap_or_default(),
    ));
    std::env::join_paths(folders).unwrap_or_default()
}

/// What a command printed and whether it ended well.
#[derive(Debug)]
struct Ran {
    /// Standard output and error in the order they were printed, with colour on.
    text: String,
    /// Whether the command exited with status 0.
    success: bool,
}

/// Runs one command in `cwd` and returns what it printed to standard output and error, in the
/// order it printed it, with colour on.
fn run_command(
    command: &str,
    cwd: &Path,
    tools: &Tools<'_>,
    env: &[(String, String)],
) -> Result<Ran, String> {
    use std::io::Read;
    let words = words(command)?;
    let Some((program, args)) = words.split_first() else {
        return Err("an empty command".into());
    };
    let program = match program.as_str() {
        "jacket" => tools.jacket,
        "jaic" => tools.jaic,
        "cat" => {
            let mut out = String::new();

            for file in args {
                let path = cwd.join(file);

                out.push_str(
                    &std::fs::read_to_string(&path)
                        .map_err(|e| format!("`{command}`: cannot read {}: {e}", path.display()))?,
                );
            }

            return Ok(Ran {
                text: out,
                success: true,
            });
        }
        other => {
            return Err(format!(
                "`{command}` runs `{other}`; console blocks run `jacket`, `jaic` and `cat`"
            ));
        }
    };
    let (mut reader, writer) =
        std::io::pipe().map_err(|e| format!("`{command}`: cannot make a pipe: {e}"))?;
    let mut child = {
        let mut cmd = std::process::Command::new(program);

        // What a reader's terminal would not have, or would set differently. A block's own
        // settings (`env`) come after, so they win.
        for var in [
            &jacket_config::env::CI,
            &jacket_config::env::NO_COLOR,
            &jacket_config::env::DIAGNOSTICS,
            &jacket_config::env::COLUMNS,
            &jacket_config::env::GITHUB_TOKEN,
            &jacket_config::env::GITLAB_TOKEN,
        ] {
            cmd.env_remove(var.name);
        }

        cmd.args(args)
            .current_dir(cwd)
            .stdin(std::process::Stdio::null())
            .stdout(
                writer
                    .try_clone()
                    .map_err(|e| format!("`{command}`: cannot share a pipe: {e}"))?,
            )
            .stderr(writer)
            // The library is the one beside the programs, as an installed jacket finds it.
            .env_remove(jacket_config::env::STDLIB.name)
            .env("PATH", path_with(tools.jacket))
            .env(jacket_config::env::FORCE_COLOR.name, "1")
            // A UTF-8 terminal: the locale says so, and the pipe the output is read from is not a
            // terminal, so the glyphs (`❯ · × ✓`) are chosen outright and not by detection.
            .env("TERM", "xterm-256color")
            .env("LC_ALL", "en_US.UTF-8")
            .env("LANG", "en_US.UTF-8")
            .env_remove("LC_CTYPE")
            .env(jacket_config::env::DIAGNOSTICS.name, "unicode")
            // The status lines a terminal shows, without the line redrawn in place.
            .env(jacket_config::env::PROGRESS.name, "plain")
            .envs(env.iter().map(|(k, v)| (k, v)));

        cmd.spawn()
            .map_err(|e| format!("cannot run `{command}`: {e}"))?
        // `cmd` and its copies of the pipe's write end are dropped here, so the read below ends
        // when the child exits.
    };
    let mut out = Vec::new();
    let read = reader.read_to_end(&mut out);

    let status = child
        .wait()
        .map_err(|e| format!("`{command}` did not finish: {e}"))?;

    read.map_err(|e| format!("cannot read what `{command}` printed: {e}"))?;

    let text = String::from_utf8_lossy(&out).into_owned();

    reject_checkout_toolchain(command, &text)?;
    reject_missing_tool(command, &text)?;
    Ok(Ran {
        text,
        success: status.success(),
    })
}

/// Whether `output` shows a failure whatever the exit status was: the verdict of a build or run
/// that failed (`x failed in front end`), or an error message (`error: ...`, `error[code]: ...`).
fn shows_failure(output: &str) -> bool {
    strip_escapes(output).lines().any(|line| {
        let line = line.trim_start();

        ["x failed", "\u{d7} failed", "error:", "error["]
            .iter()
            .any(|start| line.starts_with(start))
    })
}

/// Whether `output` shows a warning: a diagnostic of that severity, with or without its place in
/// front (`warning[unused]: ...`, `a.jai:1:2: warning: ...`).
fn has_warning(output: &str) -> bool {
    static WARNING: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| {
        regex_lite::Regex::new(r"(?:^|: )warning(?:\[[A-Za-z0-9_-]+\])?: ").expect("valid pattern")
    });

    strip_escapes(output)
        .lines()
        .any(|line| WARNING.is_match(line.trim_start()))
}

/// Runs a block's commands in turn, in its folder, and returns their output. Files they make are
/// removed afterwards; changing a file that was there is an error, so a block leaves its folder
/// as it found it.
fn run_block(
    block: &Block,
    dir: &Path,
    world: Option<&Path>,
    tools: &Tools<'_>,
) -> Result<Vec<Run>, String> {
    if !dir.is_dir() {
        return Err(format!("the folder {} does not exist", dir.display()));
    }

    // In a world the commands run in a copy of the folder that is a git repository of its own,
    // and the copy goes away with the world.
    if let Some(world) = world {
        let world = world::World::open(world, dir)?;

        return run_commands(block, world.project(), tools, &world.env());
    }

    let before = files(dir)?;
    let mut had = Vec::new();

    folders(dir, &mut had);
    let (out, failure) = match run_commands(block, dir, tools, &[]) {
        Ok(out) => (out, None),
        Err(e) => (Vec::new(), Some(e)),
    };

    let after = files(dir)?;
    let mut now = Vec::new();

    folders(dir, &mut now);

    for path in after.keys().filter(|p| !before.contains_key(*p)) {
        let _ = std::fs::remove_file(path);
    }

    for path in now.iter().rev().filter(|p| !had.contains(p)) {
        let _ = std::fs::remove_dir(path);
    }

    if let Some(e) = failure {
        return Err(e);
    }

    let changed: Vec<String> = before
        .iter()
        .filter(|(path, bytes)| after.get(*path) != Some(*bytes))
        .map(|(path, _)| path.display().to_string())
        .collect();

    if !changed.is_empty() {
        return Err(format!(
            "the commands changed {}; a console block must leave its folder as it found it",
            changed.join(", ")
        ));
    }

    Ok(out)
}

/// The files a block's `seed` settings place in its folder. Dropping it removes them and the
/// folders it had to make.
struct Seeded {
    files: Vec<PathBuf>,
    folders: Vec<PathBuf>,
}

impl Seeded {
    /// Copies each source (from `guide_dir`) to its destination (from `dir`). A destination that
    /// is already there is an error: a seed never replaces what the folder holds.
    fn place(seed: &[(String, String)], guide_dir: &Path, dir: &Path) -> Result<Seeded, String> {
        let mut placed = Seeded {
            files: Vec::new(),
            folders: Vec::new(),
        };

        for (from, to) in seed {
            let source = guide_dir.join(from);
            let target = dir.join(to);

            if target.exists() {
                return Err(format!(
                    "the seed target {} is already there",
                    target.display()
                ));
            }

            let mut missing = Vec::new();
            let mut up = target.parent();

            while let Some(folder) = up.filter(|f| !f.exists()) {
                missing.push(folder.to_path_buf());
                up = folder.parent();
            }

            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
            }

            placed.folders.extend(missing.into_iter().rev());
            std::fs::copy(&source, &target).map_err(|e| {
                format!(
                    "cannot copy the seed {} to {}: {e}",
                    source.display(),
                    target.display()
                )
            })?;
            placed.files.push(target);
        }

        Ok(placed)
    }
}

impl Drop for Seeded {
    fn drop(&mut self) {
        for file in &self.files {
            let _ = std::fs::remove_file(file);
        }

        for folder in self.folders.iter().rev() {
            let _ = std::fs::remove_dir(folder);
        }
    }
}

/// Runs a block's commands in turn in `dir` and returns their output.
fn run_commands(
    block: &Block,
    dir: &Path,
    tools: &Tools<'_>,
    env: &[(String, String)],
) -> Result<Vec<Run>, String> {
    let mut out = Vec::new();

    let (mut failed, mut warned) = (false, false);

    for run in &block.runs {
        let ran = run_command(&run.command, dir, tools, env)?;
        let did_fail = !ran.success || shows_failure(&ran.text);
        let did_warn = has_warning(&ran.text);

        if did_fail && !block.fails {
            return Err(format!(
                "`{}` failed, and a guide shows what works; fix the command, or mark the block `fails` if the failure is the point:\n{}",
                run.command,
                strip_escapes(&ran.text).trim_end()
            ));
        }

        if did_warn && !block.warns {
            return Err(format!(
                "`{}` printed a warning, and a guide shows what works; fix the cause, or mark the block `warns` if the warning is the point:\n{}",
                run.command,
                strip_escapes(&ran.text).trim_end()
            ));
        }

        failed |= did_fail;
        warned |= did_warn;
        out.push(Run {
            command: run.command.clone(),
            output: trim_end_lines(&ran.text.replace("\r\n", "\n")),
        });
    }

    if block.fails && !failed {
        return Err("the block says `fails`, but none of its commands failed".into());
    }

    if block.warns && !warned {
        return Err("the block says `warns`, but none of its commands printed a warning".into());
    }

    Ok(out)
}

/// What a block that is not run (a `cache` block with its capture) must not show: a failure
/// without `fails`, or a warning without `warns`. The reverse is not checked, since a failing
/// command may print nothing that says so.
fn declared_matches_text(block: &Block) -> Result<(), String> {
    if !block.fails && block.runs.iter().any(|run| shows_failure(&run.output)) {
        return Err(
            "the block shows a failure, and a guide shows what works; mark it `fails` if that is the point"
                .into(),
        );
    }

    if !block.warns && block.runs.iter().any(|run| has_warning(&run.output)) {
        return Err(
            "the block shows a warning, and a guide shows what works; mark it `warns` if that is the point"
                .into(),
        );
    }

    Ok(())
}

/// The colour capture kept beside `guide`.
pub(super) fn capture_path(guide: &Path) -> PathBuf {
    guide.with_extension("console.json")
}

fn read_capture(path: &Path) -> Result<Option<Capture>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| {
            format!(
                "{}: {e}; `jacket doc --accept` writes it again",
                path.display()
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// A captured block with the version of the tools running now.
fn shown_now(shot: &[Run]) -> Vec<Run> {
    shot.iter()
        .map(|run| Run {
            command: run.command.clone(),
            output: current(&run.output),
        })
        .collect()
}

/// Whether `shot`, a captured block, is what `block` shows: the same commands, and the same
/// text once the colours are gone, whichever version each shows.
fn matches(block: &Block, shot: &[Run]) -> bool {
    block.runs.len() == shot.len()
        && block.runs.iter().zip(shot).all(|(b, s)| {
            b.command == s.command && current(&b.output) == current(&strip(&s.output))
        })
}

static VERSION: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| {
    regex_lite::Regex::new(r"\bjaic [0-9]+\.[0-9]+\.[0-9]+\b").expect("valid pattern")
});

/// `text` with every `jaic X.Y.Z` showing the version of the tools running now. A capture and a
/// guide keep the version they were made with; the pages, the images and `--accept` show this
/// one, so nothing needs running again when the version changes.
pub(super) fn current(text: &str) -> String {
    VERSION
        .replace_all(text, concat!("jaic ", env!("CARGO_PKG_VERSION")))
        .into_owned()
}

/// The coloured pieces of an output, each with its pen and its text as `normal` compares it, so
/// a capture whose colours differ from what the command prints now counts as stale while times
/// and machine details in plain text do not.
fn colours(text: &str) -> Vec<(Pen, String)> {
    // Phase rows and a header's machine details are left out here as `normal` leaves them out.
    let text = settled(text);
    let text: Vec<&str> = text
        .lines()
        .filter(|line| !PHASE.is_match(&strip(line)))
        .map(|line| match line.find("\x1b[0m") {
            Some(end) if HEADER.is_match(&strip(line)) => &line[..end + "\x1b[0m".len()],
            _ => line,
        })
        .collect();

    pieces(&text.join("\n"))
        .into_iter()
        .filter(|(pen, _)| *pen != Pen::default())
        .map(|(pen, text)| (pen, normal(&text)))
        .collect()
}

/// A diff of what the guide shows against what the command printed.
fn diff(want: &str, got: &str, command: &str) -> String {
    similar::TextDiff::from_lines(&format!("{want}\n"), &format!("{got}\n"))
        .unified_diff()
        .header("the guide", command)
        .to_string()
}

/// Runs the console blocks of the guide at `path` and reports each one whose output differs from
/// what it printed, or whose colour capture is missing or stale; with `accept`, writes the guide
/// and the capture instead. `shown` is the guide's path in messages.
pub(super) fn check(
    path: &Path,
    shown: &str,
    tools: &Tools<'_>,
    accept: bool,
) -> Result<Vec<String>, String> {
    let md = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let blocks = blocks(&md).map_err(|e| format!("{shown}: {e}"))?;

    // The versions the guide shows are the running one's; `--accept` updates them without
    // running anything.
    let outdated: Vec<&Block> = blocks
        .iter()
        .filter(|block| {
            block
                .runs
                .iter()
                .any(|run| current(&run.output) != run.output)
        })
        .collect();
    let mut version_problems = Vec::new();
    let (md, blocks) = if outdated.is_empty() {
        (md, blocks)
    } else if accept {
        let mut text = md.clone();

        for block in outdated.iter().rev() {
            let runs: Vec<Run> = block
                .runs
                .iter()
                .map(|run| Run {
                    command: run.command.clone(),
                    output: current(&run.output),
                })
                .collect();

            text.replace_range(block.body.clone(), &body(&runs));
        }

        std::fs::write(path, &text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        let blocks = self::blocks(&text).map_err(|e| format!("{shown}: {e}"))?;

        (text, blocks)
    } else {
        for block in &outdated {
            version_problems.push(format!(
                "{shown}:{}: it shows a jaic version other than {}; `jacket doc --accept` updates it",
                block.line,
                env!("CARGO_PKG_VERSION")
            ));
        }

        (md, blocks)
    };
    let capture_file = capture_path(path);
    let stored = read_capture(&capture_file)?;
    let capture_shown = format!("{}", capture_file.display());

    if blocks.is_empty() {
        if stored.is_none() {
            return Ok(Vec::new());
        }

        if accept {
            std::fs::remove_file(&capture_file)
                .map_err(|e| format!("cannot remove {capture_shown}: {e}"))?;
            return Ok(Vec::new());
        }

        return Ok(vec![format!(
            "{capture_shown}: {shown} has no console blocks any more; `jacket doc --accept` removes it"
        )]);
    }

    let stored = stored.unwrap_or_default();
    let here = path.parent().unwrap_or(Path::new("."));
    let mut problems = version_problems;
    let mut fresh = Capture::default();
    let mut rewrites: Vec<(Range<usize>, String)> = Vec::new();

    for (n, block) in blocks.iter().enumerate() {
        let old = stored.blocks.get(n).filter(|shot| matches(block, shot));

        if block.cache
            && let Some(old) = old
        {
            declared_matches_text(block).map_err(|e| format!("{shown}:{}: {e}", block.line))?;
            fresh.blocks.push(shown_now(old));

            continue;
        }

        let dir = here.join(block.cwd.as_deref().unwrap_or("."));
        let world = block.world.as_ref().map(|w| here.join(w));
        let _seeded = Seeded::place(&block.seed, here, &dir)
            .map_err(|e| format!("{shown}:{}: {e}", block.line))?;
        let got = run_block(block, &dir, world.as_deref(), tools)
            .map_err(|e| format!("{shown}:{}: {e}", block.line))?;
        let same = block
            .runs
            .iter()
            .zip(&got)
            .all(|(want, got)| normal(&want.output) == normal(&strip(&got.output)));

        if same
            && let Some(old) = old
            && old
                .iter()
                .zip(&got)
                .all(|(old, got)| colours(&old.output) == colours(&got.output))
        {
            fresh.blocks.push(shown_now(old));
            continue;
        }

        if accept {
            let text: Vec<Run> = got
                .iter()
                .map(|r| Run {
                    command: r.command.clone(),
                    output: strip(&r.output),
                })
                .collect();

            rewrites.push((block.body.clone(), body(&text)));
            fresh.blocks.push(got);

            continue;
        }

        if same {
            problems.push(format!(
                "{shown}:{}: the colours in {capture_shown} (or the version they show) are missing or out of date; `jacket doc --accept` writes them",
                block.line
            ));
            continue;
        }

        for (want, got) in block.runs.iter().zip(&got) {
            let (want, got) = (normal(&want.output), normal(&strip(&got.output)));

            if want != got {
                problems.push(format!(
                    "{shown}:{}: `{}` printed something else:\n{}`jacket doc --accept` writes what it printed into the guide",
                    block.line,
                    block.runs[0].command,
                    diff(&want, &got, &format!("`{}`", block.runs[0].command))
                ));
                break;
            }
        }
    }

    // The images of the blocks that name one, from the captures just made.
    if accept || problems.is_empty() {
        for (block, shot) in blocks.iter().zip(&fresh.blocks) {
            let Some(name) = &block.svg else {
                continue;
            };
            let file = here.join(format!("{name}.svg"));
            let svg = super::console_svg::render(shot);

            if std::fs::read_to_string(&file).is_ok_and(|have| have == svg) {
                continue;
            }

            if accept {
                std::fs::write(&file, svg)
                    .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
            } else {
                problems.push(format!(
                    "{shown}:{}: {} is missing or out of date; `jacket doc --accept` writes it",
                    block.line,
                    file.display()
                ));
            }
        }
    }

    if stored.blocks.len() > blocks.len() && !accept && problems.is_empty() {
        problems.push(format!(
            "{capture_shown}: it has more blocks than {shown}; `jacket doc --accept` writes it again"
        ));
    }

    if accept {
        if !rewrites.is_empty() {
            let mut md = md;

            for (range, text) in rewrites.into_iter().rev() {
                md.replace_range(range, &text);
            }

            std::fs::write(path, md)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        }

        if fresh != stored {
            let json = serde_json::to_string_pretty(&fresh).map_err(|e| e.to_string())?;

            std::fs::write(&capture_file, format!("{json}\n"))
                .map_err(|e| format!("cannot write {capture_shown}: {e}"))?;
        }
    }

    Ok(problems)
}

/// The coloured HTML of each console block of `md` whose capture beside `path` is current,
/// keyed by the block's text. Blocks without one are left out and render as plain text.
pub(super) fn rendered(path: &Path, md: &str) -> HashMap<String, String> {
    let (Ok(blocks), Ok(Some(capture))) = (blocks(md), read_capture(&capture_path(path))) else {
        return HashMap::default();
    };

    blocks
        .iter()
        .zip(&capture.blocks)
        .filter(|(block, shot)| matches(block, shot))
        .map(|(block, shot)| (md[block.body.clone()].to_owned(), html(shot)))
        .collect()
}

/// A captured block as HTML: each command after a prompt, then its output in the colours it
/// was printed in.
fn html(runs: &[Run]) -> String {
    let mut out = String::new();

    for (n, run) in runs.iter().enumerate() {
        if n > 0 {
            out.push('\n');
        }

        out.push_str("<span class=\"prompt\">$ </span>");
        out.push_str(&escape(&run.command));

        if !run.output.is_empty() {
            out.push('\n');
            out.push_str(&ansi_html(&current(&run.output)));
        }
    }

    out
}

/// The text style SGR escape sequences select.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Pen {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    /// 0 to 7 the colours, 8 to 15 their bright forms.
    pub color: Option<u8>,
}

/// The colour names, in SGR order.
pub(super) const COLOR_NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

impl Pen {
    fn classes(self) -> String {
        let mut c = Vec::new();

        if self.bold {
            c.push("ansi-bold".to_owned());
        }

        if self.dim {
            c.push("ansi-dim".to_owned());
        }

        if self.italic {
            c.push("ansi-italic".to_owned());
        }

        if self.underline {
            c.push("ansi-underline".to_owned());
        }

        if let Some(n) = self.color {
            let bright = if n >= 8 {
                "bright-"
            } else {
                ""
            };

            c.push(format!("ansi-{bright}{}", COLOR_NAMES[usize::from(n % 8)]));
        }

        c.join(" ")
    }
}

/// `text` cut where the style changes: each piece with the pen it was printed in. Pieces may hold
/// line breaks. Sequences other than SGR are dropped.
pub(super) fn pieces(text: &str) -> Vec<(Pen, String)> {
    let mut out = Vec::new();
    let mut pen = Pen::default();
    let mut chars = text.chars().peekable();
    let mut run = String::new();

    while let Some(c) = chars.next() {
        if c != '\x1b' || chars.peek() != Some(&'[') {
            run.push(c);
            continue;
        }

        chars.next();
        let mut params = String::new();
        let mut last = None;

        for c in chars.by_ref() {
            if c.is_ascii_alphabetic() {
                last = Some(c);
                break;
            }

            params.push(c);
        }

        if last != Some('m') {
            continue;
        }

        if !run.is_empty() {
            out.push((pen, std::mem::take(&mut run)));
        }

        let codes: Vec<u8> = if params.is_empty() {
            vec![0]
        } else {
            params
                .split(';')
                .filter_map(|p| p.parse::<u8>().ok())
                .collect()
        };

        for code in codes {
            match code {
                0 => pen = Pen::default(),
                1 => pen.bold = true,
                2 => pen.dim = true,
                3 => pen.italic = true,
                4 => pen.underline = true,
                22 => (pen.bold, pen.dim) = (false, false),
                23 => pen.italic = false,
                24 => pen.underline = false,
                30..=37 => pen.color = Some(code - 30),
                39 => pen.color = None,
                90..=97 => pen.color = Some(code - 90 + 8),
                _ => {}
            }
        }
    }

    if !run.is_empty() {
        out.push((pen, run));
    }

    out
}

/// Text with SGR escape sequences as HTML spans: bold, dim, italic, underline and the 16
/// colours, as `ansi-*` classes the theme styles. Other sequences are dropped.
pub(super) fn ansi_html(text: &str) -> String {
    let mut out = String::new();

    for (pen, run) in pieces(text) {
        if pen == Pen::default() {
            out.push_str(&escape(&run));
        } else {
            out.push_str(&format!(
                "<span class=\"{}\">{}</span>",
                pen.classes(),
                escape(&run)
            ));
        }
    }

    out
}
