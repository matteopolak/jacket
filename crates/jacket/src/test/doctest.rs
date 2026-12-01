//! Doc tests: the ```` ```jai ```` blocks in a library's doc comments, each built and run as a
//! program of its own that imports the library.
//!
//! The doc comments come from `jaic -doc_comments`, which reads the library with the compiler's
//! parser: the docs above each constant declaration (also in `#if` branches) and the comment
//! that opens `module.jai` (the module's own docs). A block with a `main` is used as it is;
//! otherwise its lines are the body of a generated procedure, with its `#import` and `#load`
//! lines moved to file level. Either way the program runs the example through the Testing module,
//! so a failed `assert` or `expect` fails the doc test. Options follow `jai` on the fence:
//! `ignore`, `no_run`, `compile_fail`, `should_fail`, and the notes of a test (`only(linux)`).
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use super::build::{Toolchain, compile_output, program_and_args};
use super::exec::{Ending, Failure, Invocation, Live};
use super::golden::{self, Checked};
use super::jobs::ending_text;
use super::options::TestOptions;

/// How a doc block is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Built and run; it must exit cleanly.
    Run,
    /// Type-checked only.
    NoRun,
    /// Must not compile.
    CompileFail,
    /// Built and run; it must fail (a failed check, an assert, a crash or a nonzero exit).
    ShouldFail,
}

/// One example from a doc comment.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Block {
    /// `Module.symbol#n`, or `Module#n` for the module's own docs.
    pub name: String,
    pub file: PathBuf,
    /// The line of the opening fence.
    pub line: u32,
    pub code: String,
    pub mode: Mode,
    /// `ignore` and the test notes on the fence (`only(linux)`).
    pub options: TestOptions,
    /// Fence words that are not options, to warn about.
    pub problems: Vec<String>,
}

const ENTRY_POINT: &str = "__jacket_doc_main";

/// The `#run` that makes `ENTRY_POINT` the program's entry.
const SET_ENTRY_POINT: &str = "#run {\n    \
     C :: #import \"Compiler\";\n    \
     options := C.get_build_options();\n    \
     options.entry_point_name = \"__jacket_doc_main\";\n    \
     C.set_build_options(options);\n}";

/// One doc comment as `jaic -doc_comments` prints it.
struct DocComment {
    file: PathBuf,
    line: u32,
    /// `None` for the module's own docs.
    symbol: Option<String>,
    text: String,
    /// The docs are the target's, shown on an alias: its examples run under the target.
    forwarded: bool,
}

/// `field` with the escapes of `jaic -doc_comments` undone.
fn unescape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();

    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }

        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }

    out
}

fn parse_records(text: &str) -> Vec<DocComment> {
    text.lines()
        .filter_map(|record| {
            let mut fields = record.split('\t');
            let file = PathBuf::from(unescape(fields.next()?));
            let line = fields.next()?.parse().ok()?;
            let symbol = unescape(fields.next()?);
            let text = unescape(fields.next()?);
            let forwarded = fields.next().is_some_and(|f| !f.is_empty());

            Some(DocComment {
                file,
                line,
                symbol: (!symbol.is_empty()).then_some(symbol),
                text,
                forwarded,
            })
        })
        .collect()
}

/// The command line of `jaic -doc_comments` for the library in `dir`, which finds imported
/// modules in `import_dirs` as the compiler does.
fn doc_comments_args(dir: &Path, import_dirs: &[PathBuf]) -> Vec<OsString> {
    let mut args = Vec::new();

    for import_dir in import_dirs {
        args.extend(["-import_dir".into(), import_dir.into()]);
    }

    args.extend(["-doc_comments".into(), dir.into()]);
    args
}

/// Every doc block of the library `module` in `dir`, as `jaic -doc_comments` finds its docs. A
/// file in `seen` was read for an earlier library and is not read again. `import_dirs` are the
/// `-import_dir` folders the tests are compiled with.
///
/// Fails when `jaic` cannot be started or cannot read the docs: a library whose examples were
/// not read has not been tested.
pub(crate) fn blocks(
    dir: &Path,
    module: &str,
    (jaic, stdlib): (&Path, &Path),
    import_dirs: &[PathBuf],
    seen: &mut BTreeSet<PathBuf>,
) -> Result<Vec<Block>, String> {
    let output = Command::new(jaic)
        .env(jacket_config::env::STDLIB.name, stdlib)
        .args(doc_comments_args(dir, import_dirs))
        .output();
    let records = match output {
        Ok(output) if output.status.success() => {
            parse_records(&String::from_utf8_lossy(&output.stdout))
        }
        Ok(output) => {
            return Err(format!(
                "could not read the doc comments of {}: {}",
                dir.display(),
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        Err(error) => return Err(format!("could not start `{}`: {error}", jaic.display())),
    };
    let mut claimed: BTreeSet<PathBuf> = BTreeSet::new();
    let mut counts: BTreeMap<String, u32> = BTreeMap::new();
    let mut out = Vec::new();

    for comment in records {
        if seen.contains(&comment.file) || comment.forwarded {
            continue;
        }

        claimed.insert(comment.file.clone());
        let name = match &comment.symbol {
            Some(symbol) => format!("{module}.{symbol}"),
            None => module.to_string(),
        };
        let lines: Vec<&str> = comment.text.lines().collect();

        for (offset, block) in fenced(&lines) {
            let n = counts.entry(name.clone()).or_insert(0);

            *n += 1;
            out.push(Block {
                name: format!("{name}#{n}"),
                file: comment.file.clone(),
                line: comment.line + u32::try_from(offset).unwrap_or(0),
                ..block
            });
        }
    }

    seen.extend(claimed);
    Ok(out)
}

/// The words of a fence's info string, split at commas and spaces outside parentheses:
/// `jai,only(linux, macos) no_run` is `jai`, `only(linux, macos)`, `no_run`.
fn fence_words(info: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut depth = 0usize;

    for c in info.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }

        if depth == 0 && (c == ',' || c.is_whitespace()) {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
        } else {
            word.push(c);
        }
    }

    if !word.is_empty() {
        words.push(word);
    }

    words
}

/// The name a declaration line declares (`split :: (`), if it is one.
fn declared(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let end = line
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(line.len());
    let (name, rest) = line.split_at(end);
    let starts_well = name
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_');

    (starts_well && rest.trim_start().starts_with("::")).then_some(name)
}

/// The ```` ```jai ```` blocks of a doc comment's lines, with the line each fence opens on.
pub(crate) fn fenced(lines: &[&str]) -> Vec<(usize, Block)> {
    let mut out = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let open = lines[i].trim_start();
        let indent = lines[i].len() - open.len();
        let Some(info) = open.strip_prefix("```") else {
            i += 1;
            continue;
        };
        let mut words = fence_words(info).into_iter();
        let runs = words.next().as_deref() == Some("jai");
        let start = i;
        let mut code = String::new();

        i += 1;

        while i < lines.len() && lines[i].trim() != "```" {
            let line = lines[i];
            let cut = line.len() - line.trim_start().len();

            code.push_str(&line[cut.min(indent)..]);
            code.push('\n');
            i += 1;
        }

        i += 1;

        if !runs {
            continue;
        }

        let mut block = Block {
            name: String::new(),
            file: PathBuf::new(),
            line: 0,
            code,
            mode: Mode::Run,
            options: TestOptions::default(),
            problems: Vec::new(),
        };

        for word in words {
            match word.as_str() {
                "ignore" => block.options.ignore = true,
                "no_run" => block.mode = Mode::NoRun,
                "compile_fail" => block.mode = Mode::CompileFail,
                "should_fail" => block.mode = Mode::ShouldFail,
                // The notes of a test: `only(linux)`, `skip_on(wasm)`, `timeout(5)`, ...
                note => {
                    if let Err(problem) = block.options.apply(note) {
                        block.problems.push(problem.replace("note `@", "option `"));
                    }
                }
            }
        }

        out.push((start, block));
    }

    out
}

/// Whether `code` has a file-level `main`.
pub(crate) fn has_main(code: &str) -> bool {
    code.lines()
        .any(|l| !l.starts_with([' ', '\t']) && declared(l) == Some("main"))
}

fn imports(code: &str, module: &str) -> bool {
    code.lines().any(|l| {
        let l = l.trim();
        l.starts_with("#import") && l.contains(&format!("\"{module}\""))
    })
}

/// The program that runs `block` of the library `module`, and for each of its lines the doc comment line it came from (0 for a line
/// jacket added).
pub(crate) fn generate(block: &Block, module: &str) -> (String, Vec<u32>) {
    generated(block, module, true)
}

/// `generate`, without the entry point when `entry` is false: the file is a module of a program
/// that has one (see `Batch`).
fn generated(block: &Block, module: &str, entry: bool) -> (String, Vec<u32>) {
    let mut out = String::new();
    let mut lines = Vec::new();
    let mut push = |text: &str, from: u32| {
        // `str::lines` would drop an empty source line and shift every line after it.
        for line in text.split('\n') {
            out.push_str(line);
            out.push('\n');
            lines.push(from);
        }
    };

    push(
        &format!(
            "// Written by `jacket test`: the example at {}:{}.",
            block.file.display(),
            block.line
        ),
        0,
    );

    if !imports(&block.code, "Basic") {
        push("#import \"Basic\";", 0);
    }

    if !imports(&block.code, module) {
        push(&format!("#import \"{module}\";"), 0);
    }

    // The block's lines follow its fence.
    let code: Vec<(&str, u32)> = block.code.lines().zip(block.line + 1..).collect();
    let wrapped = !has_main(&block.code);

    if wrapped {
        for &(line, from) in &code {
            let trimmed = line.trim_start();

            if trimmed.starts_with("#import") || trimmed.starts_with("#load") {
                push(trimmed, from);
            }
        }
    } else {
        for &(line, from) in &code {
            push(line, from);
        }
    }

    push("__jacket_doc_testing :: #import \"Extensions/Testing\";", 0);
    push(
        "__jacket_doc_example :: (t: *__jacket_doc_testing.Test) {",
        0,
    );

    if wrapped {
        for &(line, from) in &code {
            let trimmed = line.trim_start();

            if !(trimmed.starts_with("#import") || trimmed.starts_with("#load")) {
                push(&format!("    {line}"), from);
            }
        }
    } else {
        push("    main();", 0);
    }

    if entry {
        push(
            &format!(
                "}}\n\
                 {ENTRY_POINT} :: () {{\n    \
                 __jacket_doc_testing.run_example(__jacket_doc_example);\n}}\n\
                 {SET_ENTRY_POINT}"
            ),
            0,
        );
    } else {
        push("}", 0);
    }

    (out, lines)
}

/// The program that shows `block` of the library `module` on its own, for a reader to open in a
/// playground: the example as `main` (its lines become the body of one when it has none), with
/// the imports it needs. `None` when the example leans on the test harness (`expect`, `t.`).
pub(crate) fn standalone(block: &Block, module: &str) -> Option<String> {
    // `t.` as a whole word is the harness's test handle.
    let leans = |line: &str| {
        let code = line.split("//").next().unwrap_or("");

        code.contains("expect")
            || code.match_indices("t.").any(|(i, _)| {
                !code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '.')
            })
    };

    if block.code.lines().any(leans) {
        return None;
    }

    let mut out = String::new();

    if !imports(&block.code, "Basic") {
        out.push_str("#import \"Basic\";\n");
    }

    if !imports(&block.code, module) {
        out.push_str(&format!("#import \"{module}\";\n"));
    }

    if has_main(&block.code) {
        out.push_str(&block.code);
        return Some(out);
    }

    let (header, body): (Vec<&str>, Vec<&str>) = block.code.lines().partition(|l| {
        let t = l.trim_start();
        t.starts_with("#import") || t.starts_with("#load")
    });

    for line in header {
        out.push_str(line.trim_start());
        out.push('\n');
    }

    out.push_str("\nmain :: () {\n");

    for line in body {
        if line.is_empty() {
            out.push('\n');
        } else {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
    }

    out.push_str("}\n");
    Some(out)
}

/// A program with a hole for the example's text, so a page can run what a reader edited. The
/// parts around the hole are fixed; the script in `doc/site/assets/site.js` fills it the same way
/// from the JSON form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Template {
    pub head: String,
    pub middle: String,
    pub tail: String,
    /// The text is the body of a procedure: its `#import` and `#load` lines go after the head
    /// and the rest is indented. Otherwise it goes in as written.
    pub wrapped: bool,
    /// Whether an empty line of an indented body gets the indent too.
    pub pad_blank: bool,
}

impl Template {
    #[cfg(test)]
    fn fill(&self, code: &str) -> String {
        let mut out = self.head.clone();

        if self.wrapped {
            let (header, body): (Vec<&str>, Vec<&str>) = code.lines().partition(|l| {
                let t = l.trim_start();
                t.starts_with("#import") || t.starts_with("#load")
            });

            for line in header {
                out.push_str(line.trim_start());
                out.push('\n');
            }

            out.push_str(&self.middle);

            for line in body {
                if !line.is_empty() || self.pad_blank {
                    out.push_str("    ");
                }

                out.push_str(line);
                out.push('\n');
            }
        } else {
            for line in code.lines() {
                out.push_str(line);
                out.push('\n');
            }

            out.push_str(&self.middle);
        }

        out.push_str(&self.tail);
        out
    }
}

/// The imports a program for `module` starts with unless `code` has them.
fn default_imports(code: &str, module: &str) -> String {
    let mut out = String::new();

    if !imports(code, "Basic") {
        out.push_str("#import \"Basic\";\n");
    }

    if !imports(code, module) {
        out.push_str(&format!("#import \"{module}\";\n"));
    }

    out
}

/// `generate` with the example's text left open.
pub(crate) fn generate_template(block: &Block, module: &str) -> Template {
    let mut head = format!(
        "// Written by `jacket test`: the example at {}:{}.\n",
        block.file.display(),
        block.line
    );

    head.push_str(&default_imports(&block.code, module));
    let wrapped = !has_main(&block.code);
    let intro = "__jacket_doc_testing :: #import \"Extensions/Testing\";\n\
                 __jacket_doc_example :: (t: *__jacket_doc_testing.Test) {\n";
    let tail = format!(
        "}}\n\
         {ENTRY_POINT} :: () {{\n    \
         __jacket_doc_testing.run_example(__jacket_doc_example);\n}}\n\
         #run {{\n    \
         C :: #import \"Compiler\";\n    \
         options := C.get_build_options();\n    \
         options.entry_point_name = \"{ENTRY_POINT}\";\n    \
         C.set_build_options(options);\n}}\n"
    );

    Template {
        head,
        middle: if wrapped {
            intro.into()
        } else {
            format!("{intro}    main();\n")
        },
        tail,
        wrapped,
        pad_blank: true,
    }
}

/// `standalone` with the example's text left open. It exists for every example; whether to offer
/// it is the caller's call (see `standalone`).
pub(crate) fn standalone_template(block: &Block, module: &str) -> Template {
    let head = default_imports(&block.code, module);

    if has_main(&block.code) {
        Template {
            head,
            middle: String::new(),
            tail: String::new(),
            wrapped: false,
            pad_blank: false,
        }
    } else {
        Template {
            head,
            middle: "\nmain :: () {\n".into(),
            tail: "}\n".into(),
            wrapped: true,
            pad_blank: false,
        }
    }
}

/// `text` with each `.../doc.jai:N` that came from the doc comment written as its place there.
fn relabel(text: &str, lines: &[u32], file: &Path) -> String {
    const NAME: &str = "doc.jai:";
    let mut out = String::new();
    let mut rest = text;

    while let Some(at) = rest.find(NAME) {
        let digits_at = at + NAME.len();
        let digits = rest[digits_at..]
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len() - digits_at);
        let line: usize = rest[digits_at..digits_at + digits].parse().unwrap_or(0);
        // The path before the name runs back to a space or the start of the line.
        let path_at = rest[..at]
            .rfind(|c: char| c.is_whitespace())
            .map_or(0, |n| n + 1);

        match line.checked_sub(1).and_then(|i| lines.get(i)) {
            Some(&from) if from > 0 => {
                out.push_str(&rest[..path_at]);
                out.push_str(&format!("{}:{from}", file.display()));
            }
            _ => out.push_str(&rest[..digits_at + digits]),
        }

        rest = &rest[digits_at + digits..];
    }

    out.push_str(rest);
    out
}

/// The examples of one library built together, so a root costs one compile instead of one per
/// example. Each example is a module of a generated program (`ex-N/doc.jai`); the program runs the
/// example whose number it is given, one process each, so every example keeps its own output,
/// exit status and timeout. `no_run` examples (and every example under `--check-only`) are
/// type-checked together instead. An example the compiler rejects is dropped from the batch and
/// left to be built alone, which reports its own errors; `compile_fail` examples are always alone.
#[derive(Default)]
pub(crate) struct Batch {
    /// Examples (indexes in the library's blocks) type-checked together without a problem.
    checked: BTreeSet<usize>,
    /// The program that runs the examples in `built`.
    exe: Option<PathBuf>,
    built: BTreeSet<usize>,
}

/// The ways a batch is grouped: built to run, or only type-checked.
#[derive(Clone, Copy, PartialEq)]
enum Group {
    Run,
    Check,
}

impl Batch {
    /// The command that runs example `index` of the built program, if it is part of it.
    fn program(&self, index: usize, toolchain: &Toolchain, cwd: &Path) -> Option<Invocation> {
        let exe = self.exe.as_ref().filter(|_| self.built.contains(&index))?;
        let (program, args) = program_and_args(exe, &toolchain.runner, &[index.to_string()]);

        Some(Invocation {
            program,
            args,
            cwd: cwd.to_path_buf(),
            env: toolchain.jaic_env(),
            ..Invocation::default()
        })
    }

    /// Builds the examples `wanted` (indexes in `blocks`) of the library `module` together. Under
    /// `--interp`, with coverage, or for fewer than two examples there is nothing to share, and
    /// the batch is empty.
    pub(crate) fn build(
        blocks: &[Block],
        wanted: &[usize],
        module: &str,
        root_flags: &[String],
        toolchain: &Toolchain,
        (work, cwd): (&Path, &Path),
    ) -> Self {
        let mut batch = Self::default();

        if toolchain.interp || toolchain.coverage || toolchain.coverage_dir.is_some() {
            return batch;
        }

        let in_group = |group: Group| -> Vec<usize> {
            wanted
                .iter()
                .copied()
                .filter(|&i| match blocks[i].mode {
                    Mode::CompileFail => false,
                    Mode::NoRun => group == Group::Check,
                    Mode::Run | Mode::ShouldFail => {
                        group
                            == if toolchain.check_only {
                                Group::Check
                            } else {
                                Group::Run
                            }
                    }
                })
                .collect()
        };

        for group in [Group::Run, Group::Check] {
            let members = in_group(group);

            if members.len() < 2 {
                continue;
            }

            let dir = work.join(match group {
                Group::Run => "doc-batch-run",
                Group::Check => "doc-batch-check",
            });
            let (sound, exe) = build_group(
                blocks,
                &members,
                module,
                group,
                root_flags,
                toolchain,
                (&dir, cwd),
            );

            match group {
                Group::Run => {
                    batch.built = sound;
                    batch.exe = exe;
                }
                Group::Check => batch.checked = sound,
            }
        }

        batch
    }
}

/// The program that imports the examples `group` as modules and runs the one it is told.
fn batch_source(group: &[usize]) -> String {
    let mut out = String::from(
        "// Written by `jacket test`: the doc examples of a library.\n\
         #import \"Basic\";\n\
         __jacket_doc_testing :: #import \"Extensions/Testing\";\n",
    );

    for index in group {
        out.push_str(&format!(
            "ex_{index} :: #import,file \"ex-{index}/doc.jai\";\n"
        ));
    }

    out.push_str(&format!(
        "{ENTRY_POINT} :: () {{\n    \
         arguments := __jacket_doc_testing.command_line();\n    \
         name := ifx arguments.count > 1 then arguments[1] else \"\";\n"
    ));

    for index in group {
        out.push_str(&format!(
            "    if name == \"{index}\" {{ __jacket_doc_testing.run_example(ex_{index}.__jacket_doc_example); return; }}\n"
        ));
    }

    out.push_str(
        "    print(\"no doc example %\\n\", name, to_standard_error = true);\n    \
         __jacket_doc_testing.leave(2);\n}\n",
    );
    out.push_str(SET_ENTRY_POINT);
    out.push('\n');
    out
}

/// The examples a compiler's diagnostics point into (`.../ex-N/doc.jai:LINE`).
fn failed_examples(diagnostics: &str) -> BTreeSet<usize> {
    let mut found = BTreeSet::new();
    let mut rest = diagnostics;

    while let Some(at) = rest.find("ex-") {
        let after = &rest[at + 3..];
        let digits = after
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after.len());
        let separated = rest[..at].ends_with(['/', '\\']);
        let named = after[digits..]
            .strip_prefix(['/', '\\'])
            .is_some_and(|tail| tail.starts_with("doc.jai"));

        if separated
            && named
            && digits > 0
            && let Ok(index) = after[..digits].parse()
        {
            found.insert(index);
        }

        rest = after;
    }

    found
}

/// Compiles `group` (indexes in `blocks`) as one program, dropping the examples the compiler
/// rejects and trying again: the examples that built, and the program when `group` is `Run`.
fn build_group(
    blocks: &[Block],
    group: &[usize],
    module: &str,
    kind: Group,
    root_flags: &[String],
    toolchain: &Toolchain,
    (dir, cwd): (&Path, &Path),
) -> (BTreeSet<usize>, Option<PathBuf>) {
    let mut members = group.to_vec();
    let mut written = BTreeSet::new();
    let none = (BTreeSet::new(), None);

    // Each round drops what the last one named, so a few rounds settle all but a hopeless batch.
    for _ in 0..4 {
        if members.len() < 2 {
            return none;
        }

        for &index in &members {
            if !written.insert(index) {
                continue;
            }

            let folder = dir.join(format!("ex-{index}"));
            let text = generated(&blocks[index], module, false).0;

            if std::fs::create_dir_all(&folder)
                .and_then(|()| std::fs::write(folder.join("doc.jai"), text))
                .is_err()
            {
                return none;
            }
        }

        let source = dir.join("batch.jai");

        if std::fs::write(&source, batch_source(&members)).is_err() {
            return none;
        }

        let result = match kind {
            Group::Run => golden::executable(&source, root_flags, toolchain, dir, cwd).map(Some),
            Group::Check => toolchain
                .jaic_command()
                .arg(&source)
                .args(["-check", "-no_dce", "-quiet"])
                .args(&toolchain.flags)
                .args(root_flags)
                .current_dir(dir)
                .output()
                .map_err(|error| error.to_string())
                .and_then(|output| {
                    if output.status.success() {
                        Ok(None)
                    } else {
                        Err(compile_output(&output))
                    }
                }),
        };

        match result {
            Ok(exe) => return (members.into_iter().collect(), exe),
            Err(diagnostics) => {
                let bad = failed_examples(&diagnostics);
                let before = members.len();

                members.retain(|index| !bad.contains(index));

                if members.len() == before {
                    return none;
                }
            }
        }
    }

    none
}

/// Builds `block` in `work` and checks it as its mode says. Diagnostics and stack traces name
/// the doc comment's lines, not the generated program's.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check(
    (block, index): (&Block, usize),
    module: &str,
    root_flags: &[String],
    toolchain: &Toolchain,
    batch: &Batch,
    (work, cwd): (&Path, &Path),
    timeout: Option<Duration>,
    live: &mut dyn FnMut(Live),
) -> Checked {
    // Type-checked with the others and found sound.
    if batch.checked.contains(&index) {
        return Checked {
            passed: true,
            ..Checked::default()
        };
    }

    let lines = generate(block, module).1;
    let (mut checked, ending) = match batch.program(index, toolchain, cwd) {
        Some(invocation) => run_built(block, &invocation, timeout, live),
        None => check_program(
            block, module, root_flags, toolchain, work, cwd, timeout, live,
        ),
    };

    for problem in &mut checked.problems {
        *problem = relabel(problem, &lines, &block.file);
    }

    for stream in [&mut checked.stdout, &mut checked.stderr] {
        let text = relabel(&String::from_utf8_lossy(stream), &lines, &block.file);

        *stream = text.into_bytes();
    }

    let Some(ending) = ending else {
        return checked;
    };

    // A failed check prints its place and stops the example with status 1: show it like a
    // test's failure, and keep only the rest of standard error.
    if ending == Ending::Exited(1) {
        let stderr = String::from_utf8_lossy(&checked.stderr).into_owned();
        let (failures, rest) = reported_failures(&format!("doc: {}", block.name), &stderr);

        if !failures.is_empty() {
            checked.failures = failures;
            checked.stderr = rest.into_bytes();
            checked.passed = false;

            return checked;
        }
    }

    checked
        .problems
        .push(format!("the example {}", ending_text(&ending)));
    checked.passed = false;
    checked
}

/// The failed checks an example's standard error names, and the rest of it. The Testing module
/// prints each as `FILE:LINE: MESSAGE`, with the message's later lines indented four spaces.
fn reported_failures(test: &str, stderr: &str) -> (Vec<Failure>, String) {
    let mut failures: Vec<Failure> = Vec::new();
    let mut rest = String::new();
    let mut open = false;

    for line in stderr.lines() {
        if open && let Some(more) = line.strip_prefix("    ") {
            let failure = failures.last_mut().expect("an open failure");

            failure.message.push('\n');
            failure.message.push_str(more);

            continue;
        }

        open = false;

        if let Some(failure) = failure_line(test, line) {
            failures.push(failure);
            open = true;
        } else {
            rest.push_str(line);
            rest.push('\n');
        }
    }

    (failures, rest)
}

/// `FILE.jai:LINE: MESSAGE` as a failure, or `None` for any other line.
fn failure_line(test: &str, line: &str) -> Option<Failure> {
    let (place, message) = line.split_once(".jai:")?;
    let (number, message) = message.split_once(": ")?;

    Some(Failure {
        test: test.to_owned(),
        file: format!("{place}.jai"),
        line: number.parse().ok()?,
        message: message.trim_end().to_owned(),
    })
}

#[allow(clippy::too_many_arguments)]
fn check_program(
    block: &Block,
    module: &str,
    root_flags: &[String],
    toolchain: &Toolchain,
    work: &Path,
    cwd: &Path,
    timeout: Option<Duration>,
    live: &mut dyn FnMut(Live),
) -> (Checked, Option<Ending>) {
    let mut checked = Checked::default();
    let source = work.join("doc.jai");
    let (text, _) = generate(block, module);

    if let Err(error) = std::fs::write(&source, text) {
        checked
            .problems
            .push(format!("cannot write {}: {error}", source.display()));
        return (checked, None);
    }

    if toolchain.check_only || matches!(block.mode, Mode::NoRun | Mode::CompileFail) {
        let output = toolchain
            .jaic_command()
            .arg(&source)
            .arg("-check")
            .arg("-quiet")
            .args(&toolchain.flags)
            .args(root_flags)
            .current_dir(work)
            .output();

        match output {
            Err(error) => checked.problems.push(format!(
                "could not start `{}`: {error}",
                toolchain.jaic.display()
            )),
            Ok(output) if block.mode != Mode::CompileFail && !output.status.success() => checked
                .problems
                .push(format!("it does not compile:\n{}", compile_output(&output))),
            Ok(output) if block.mode == Mode::CompileFail && output.status.success() => checked
                .problems
                .push("it compiled; `compile_fail` expects it not to".into()),
            Ok(_) => {}
        }

        checked.passed = checked.problems.is_empty();

        return (checked, None);
    }

    let invocation = match golden::invocation(&source, root_flags, toolchain, work, cwd) {
        Ok(invocation) => invocation,
        Err(problem) => {
            checked.problems.push(problem);
            return (checked, None);
        }
    };
    run_built(block, &invocation, timeout, live)
}

/// Runs the built example `block` and judges how it ended by its mode.
fn run_built(
    block: &Block,
    invocation: &Invocation,
    timeout: Option<Duration>,
    live: &mut dyn FnMut(Live),
) -> (Checked, Option<Ending>) {
    let mut checked = Checked::default();
    let outcome = golden::run_plain(invocation, timeout, live);

    checked.stdout = outcome.preamble_stdout;
    checked.stderr = outcome.preamble;
    let clean = outcome.ending == Ending::Exited(0);

    if outcome.ending == Ending::TimedOut {
        checked.timed_out = true;
        checked.problems.push("it timed out".into());
    } else if block.mode == Mode::ShouldFail && clean {
        checked
            .problems
            .push("it passed; `should_fail` expects it to fail".into());
    }

    checked.passed = checked.problems.is_empty();
    // An example that should run cleanly and did not: `check` says why.
    let failed =
        (block.mode == Mode::Run && !clean && !checked.timed_out).then_some(outcome.ending);
    (checked, failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_doc_comments_are_read_with_the_projects_import_dirs() {
        let args = doc_comments_args(Path::new("lib"), &["/a".into(), "/b".into()]);

        assert_eq!(
            args,
            [
                "-import_dir",
                "/a",
                "-import_dir",
                "/b",
                "-doc_comments",
                "lib"
            ]
        );
        assert_eq!(
            doc_comments_args(Path::new("lib"), &[]),
            ["-doc_comments", "lib"]
        );
    }

    #[test]
    fn a_compiler_that_cannot_start_is_an_error_not_zero_examples() {
        let error = blocks(
            Path::new("."),
            "M",
            (Path::new("/nowhere/jaic"), Path::new("/nowhere")),
            &[],
            &mut BTreeSet::new(),
        )
        .unwrap_err();

        assert!(error.contains("could not start `/nowhere/jaic`"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_doc_comment_read_is_an_error_not_zero_examples() {
        let error = blocks(
            Path::new("."),
            "M",
            (Path::new("false"), Path::new("/nowhere")),
            &[],
            &mut BTreeSet::new(),
        )
        .unwrap_err();

        assert!(error.contains("could not read the doc comments"), "{error}");
    }

    #[test]
    fn a_failed_check_in_an_example_is_a_failure_with_its_place() {
        let stderr = "x\n/lib/module.jai:7: assertion failed\nC:\\lib\\a.jai:9: got:  \"a\"\n    want: \"b\"\ny\n";
        let (failures, rest) = reported_failures("doc: M.f#1", stderr);
        let seen: Vec<_> = failures
            .iter()
            .map(|f| (f.test.as_str(), f.file.as_str(), f.line, f.message.as_str()))
            .collect();

        assert_eq!(
            seen,
            [
                ("doc: M.f#1", "/lib/module.jai", 7, "assertion failed"),
                (
                    "doc: M.f#1",
                    "C:\\lib\\a.jai",
                    9,
                    "got:  \"a\"\nwant: \"b\""
                )
            ]
        );
        assert_eq!(rest, "x\ny\n");
        assert!(
            reported_failures("t", "exited with status 1\n")
                .0
                .is_empty()
        );
    }

    #[test]
    fn records_become_blocks() {
        let text = "/a.jai\t4\tsplit\tSplits.\\n\\n```jai,no_run\\nx := 1;\\n```\\n```\\nnot jai\\n```\\n```jai ignore bogus\\ny := 2;\\n```\n/a.jai\t1\t\tModule.\\n```jai\\nexpect(true);\\n```\n";
        let comments = parse_records(text);

        assert_eq!(comments.len(), 2);
        assert!(!comments[0].forwarded);
        assert_eq!(comments[0].symbol.as_deref(), Some("split"));
        assert_eq!(comments[1].symbol, None);
        let lines: Vec<&str> = comments[0].text.lines().collect();
        let blocks = fenced(&lines);
        let summary: Vec<(usize, Mode, bool)> = blocks
            .iter()
            .map(|(at, b)| (*at, b.mode, b.options.ignore))
            .collect();

        assert_eq!(summary, [(2, Mode::NoRun, false), (8, Mode::Run, true)]);
        assert_eq!(blocks[1].1.problems, ["unknown option `bogus` (ignored)"]);
    }

    #[test]
    fn templates_fill_to_the_programs_they_stand_for() {
        let cases = [
            "#import \"Math\";\n\nx := 1;\nprint(\"%\\n\", x);\n",
            "main :: () {\n    print(\"hi\\n\");\n}\n",
        ];

        for code in cases {
            let lines: Vec<&str> = ["```jai"]
                .into_iter()
                .chain(code.lines())
                .chain(["```"])
                .collect();
            let (_, mut block) = fenced(&lines).remove(0);

            block.file = PathBuf::from("stdlib/a.jai");
            block.line = 3;
            assert_eq!(
                generate_template(&block, "Text").fill(&block.code),
                generate(&block, "Text").0
            );
            assert_eq!(
                Some(standalone_template(&block, "Text").fill(&block.code)),
                standalone(&block, "Text")
            );
        }
    }

    #[test]
    fn diagnostics_name_the_examples_they_point_into() {
        let text = "/w/doc-batch-run/ex-3/doc.jai:4:1: error: x\nC:\\w\\ex-12\\doc.jai:2: y\n/w/complex-5/doc.jai:1\n/w/batch.jai:9: z\n";

        assert_eq!(failed_examples(text), BTreeSet::from([3, 12]));
    }

    #[test]
    fn a_forwarded_record_is_read_but_not_run() {
        let text = "/a.jai\t4\thello\tExample.\\n```jai\\nx := 1;\\n```\tImpl.hello\n/b.jai\t2\tother\tPlain.\t\n";
        let comments = parse_records(text);

        assert_eq!(
            comments.iter().map(|c| c.forwarded).collect::<Vec<_>>(),
            [true, false]
        );
    }

    #[test]
    fn fence_words_keep_parentheses_whole() {
        assert_eq!(
            fence_words("jai,only(linux, macos) no_run"),
            ["jai", "only(linux, macos)", "no_run"]
        );
        let blocks = fenced(&["```jai,skip_on(wasm),timeout(3)", "x := 1;", "```"]);

        assert_eq!(blocks[0].1.options.target.skip_on[0].names, ["wasm"]);
        assert_eq!(blocks[0].1.options.timeout, Some(3));
    }

    #[test]
    fn blank_lines_in_an_example_keep_their_place() {
        let block = Block {
            name: "M.f#1".into(),
            file: "/m/module.jai".into(),
            line: 4,
            code: "main :: () {\n    x := 1;\n\n    y := 2;\n}\n".into(),
            mode: Mode::Run,
            options: TestOptions::default(),
            problems: Vec::new(),
        };
        let (text, lines) = generate(&block, "M");

        assert_eq!(text.lines().count(), lines.len());
        let y = text.lines().position(|l| l == "    y := 2;").unwrap();

        assert_eq!(lines[y], 8);
        assert_eq!(text.lines().nth(y - 1), Some(""));
        assert_eq!(lines[y - 1], 7);
    }

    #[test]
    fn bare_statements_become_a_procedure_body() {
        let block = Block {
            name: "M.f#1".into(),
            file: "/m/module.jai".into(),
            line: 4,
            code: "#import \"Math\";\nx := 1;\n".into(),
            mode: Mode::Run,
            options: TestOptions::default(),
            problems: Vec::new(),
        };
        let (text, lines) = generate(&block, "M");

        assert!(text.contains("#import \"Basic\";\n#import \"M\";\n#import \"Math\";\n"));
        let x = text.lines().position(|l| l == "    x := 1;").unwrap();

        assert_eq!(lines[x], 6);
        assert_eq!(
            relabel(
                &format!("/w/doc.jai:{}:5: error: no\nat /w/doc.jai:1", x + 1),
                &lines,
                Path::new("/m/module.jai")
            ),
            "/m/module.jai:6:5: error: no\nat /w/doc.jai:1"
        );
        assert!(text.contains("(t: *__jacket_doc_testing.Test) {\n    x := 1;\n}"));
        let with_main = Block {
            code: "#import \"M\";\nmain :: () {}\n".into(),
            ..block
        };
        let text = generate(&with_main, "M").0;

        assert!(!text.contains("#import \"M\";\n#import \"M\""));
        assert!(text.contains("main :: () {}\n"));
        assert!(text.contains("{\n    main();\n}"));
    }
}
