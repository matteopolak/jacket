//! Examples: the ```` ```jai ```` blocks of doc comments, shown as `jacket test` reads them and
//! run in the browser as the very program it builds for them.
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use super::highlight;
use super::model::Module;
use super::site::Site;
use super::view::Example;
use crate::markup::escape;
use crate::test::doctest::{self, Block, Mode, Template};
use crate::test::options::{RunMode, Target};

/// Why an example is never run, if it is: the disabled Run button's hover.
fn why_not_run(block: &Block) -> Option<String> {
    if block.options.ignore {
        return Some("Not run: the example is marked ignore.".into());
    }

    match block.mode {
        Mode::NoRun => return Some("This one is only checked to compile, not run.".into()),
        Mode::CompileFail => return Some("This one is meant not to compile.".into()),
        Mode::ShouldFail => {
            return Some("This one is meant to fail, so there is nothing to run.".into());
        }
        Mode::Run => {}
    }

    if let Some(reason) = browser_skip(block) {
        return Some(format!("Doesn't run in the browser ({reason})."));
    }

    None
}

const NO_RUNTIME: &str = "This copy of the docs has no browser compiler, so it can't run examples.";

/// Why `jacket test` would skip the block on WebAssembly, which is what the browser runs.
fn browser_skip(block: &Block) -> Option<String> {
    let target = Target {
        os: "wasm".into(),
        cpu: "wasm".into(),
        mode: RunMode::Interp,
    };
    block.options.skip_reason(&target, &[])
}

/// Base64 with the URL alphabet and no padding, for the playground's `#code=`.
pub(super) fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);

    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));

        for k in 0..=chunk.len() {
            out.push(ALPHABET[(n >> (18 - 6 * k) & 63) as usize] as char);
        }
    }

    out
}

/// Whether the playground can show the example on its own.
fn standalone_ok(block: &Block, module: &str) -> bool {
    browser_skip(block).is_none()
        && matches!(block.mode, Mode::Run | Mode::NoRun)
        && doctest::standalone(block, module).is_some()
}

fn template_json(t: &doctest::Template) -> serde_json::Value {
    serde_json::json!({
        "head": t.head, "middle": t.middle, "tail": t.tail,
        "wrapped": t.wrapped, "pad": t.pad_blank,
    })
}

/// The block a fence describes, or `None` when the fence is not Jai.
fn block(info: &str, code: &str, (file, line): (&str, usize), notes: &[String]) -> Option<Block> {
    let mut lines = vec![format!("```{info}")];

    lines.extend(code.lines().map(str::to_owned));
    lines.push("```".into());
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (_, mut found) = doctest::fenced(&refs).into_iter().next()?;

    found.file = PathBuf::from(format!("stdlib/{file}"));
    found.line = u32::try_from(line).unwrap_or(0);

    for note in notes {
        // A note that does not apply is `jacket test`'s to warn about.
        let _ = found.options.apply(note);
    }

    Some(found)
}

/// A code block that is not an example: highlighted when it is Jai (or says nothing).
pub(super) fn plain_code(site: &Site, module: &Module, info: &str, code: &str) -> Example {
    let lang = info.split([',', ' ']).next().unwrap_or("");
    let body = if lang.is_empty() || lang == "jai" {
        highlight::jai(code.trim_end(), &|name| site.call_link(module, name), None)
    } else {
        highlight::other(lang, code.trim_end()).unwrap_or_else(|| escape(code.trim_end()))
    };
    let body = numbered(lang, body);

    Example {
        plain: true,
        compact: false,
        code_html: body,
        id: None,
        note: None,
        playground_url: None,
        output_label: String::new(),
        output_html: String::new(),
        output_failed: false,
        gutter: String::new(),
        lone: false,
        marks: String::new(),
        first: 0,
        above: 0,
        below: 0,
    }
}

/// A fenced block of a doc comment on `module`'s page: an example with buttons when it is
/// ```` ```jai ````, else plain code. `file` and `line` say where the comment is, for the
/// program's header. The example runs under `runs`, the module whose file the comment is written
/// in: an alias's page shows the docs of what it names, whose examples use that module.
pub(super) fn view(
    site: &Site,
    (module, runs): (&Module, &Module),
    (file, line): (&str, usize),
    (info, code): (&str, &str),
    compact: bool,
) -> Example {
    let Some(block) = block(info, code, (file, line), &runs.test_notes) else {
        return plain_code(site, module, info, code);
    };
    let known = checked_program(info, code, runs).and_then(|p| site.known(&p, code.trim_end()));
    let shown = highlight::jai(
        code.trim_end(),
        &|name| site.call_link(module, name),
        known.as_ref(),
    );
    let skipped = why_not_run(&block);
    let text = skipped
        .is_none()
        .then(|| doctest::generate(&block, runs.import_name()).0);

    if let Some(text) = &text {
        site.add_runnable(
            &program_id(text),
            super::example_check::Program {
                label: format!("{}:{}", block.file.display(), block.line),
                text: text.clone(),
                timeout: block.options.timeout,
                expect_failure: false,
                lsp: false,
            },
        );
    }

    let note = skipped.or_else(|| (!site.runtime).then(|| NO_RUNTIME.to_owned()));
    let program = text.filter(|_| note.is_none()).map(|text| {
        let parts = serde_json::json!({
            "run": template_json(&doctest::generate_template(&block, runs.import_name())),
            "open": standalone_ok(&block, runs.import_name())
                .then(|| template_json(&doctest::standalone_template(&block, runs.import_name()))),
            "playground": site.playground_href(),
        });
        site.add_example(&text, parts.to_string())
    });
    let standalone = (standalone_ok(&block, runs.import_name()) && site.has_playground())
        .then(|| doctest::standalone(&block, runs.import_name()))
        .flatten()
        .map(|text| {
            format!(
                "{}#code={}",
                site.playground_href(),
                base64url(text.as_bytes())
            )
        });

    // A block that cannot run is static code and is numbered by its lines; a runnable one is an
    // editor, which the page numbers beside its code.
    let lines = code.trim_end().lines().count();
    let (shown, gutter) = if program.is_some() {
        (shown, gutter(0, lines))
    } else {
        (numbered("jai", shown), String::new())
    };

    Example {
        plain: false,
        compact,
        code_html: shown,
        id: program,
        note,
        playground_url: standalone,
        output_label: String::new(),
        output_html: String::new(),
        output_failed: false,
        gutter,
        lone: lines < 2,
        marks: String::new(),
        first: 0,
        above: 0,
        below: 0,
    }
}

/// The program the type checker reads for a doc-comment example of `module`: the one `jacket
/// test` runs for it. `None` when the fence is not Jai.
pub(super) fn checked_program(
    info: &str,
    code: &str,
    module: &Module,
) -> Option<super::semantic::Checked> {
    // The program's first line names the example's place, which the names do not depend on.
    let block = block(info, code, ("", 0), &[])?;
    let (text, lines) = doctest::generate_module(&block, module.import_name());
    let from: Vec<Option<usize>> = lines
        .iter()
        .map(|&l| (l > 0).then(|| l as usize - 1))
        .collect();

    Some(super::semantic::Checked::placed(text, &block.code, &from))
}

/// The programs the type checker reads for the doc-comment examples of `modules`: those of the
/// docs of each module, item and overload, which is where the pages show examples.
pub(super) fn checked_programs(modules: &[Module]) -> Vec<String> {
    fn item_docs<'a>(
        modules: &'a [Module],
        module: &'a Module,
        item: &'a super::model::Item,
        out: &mut Vec<(&'a str, &'a Module)>,
    ) {
        out.push((
            &item.docs,
            if item.docs_file.is_empty() {
                module
            } else {
                super::model::owner(modules, &item.docs_file).unwrap_or(module)
            },
        ));
        out.extend(item.overloads.iter().map(|o| {
            (
                o.docs.as_str(),
                super::model::owner(modules, &o.file).unwrap_or(module),
            )
        }));

        for variant in &item.variants {
            item_docs(modules, module, variant, out);
        }
    }

    let mut out = Vec::new();

    for module in modules {
        let mut docs = vec![(module.docs.as_str(), module)];

        for item in module.items.iter().chain(&module.private) {
            item_docs(modules, module, item, &mut docs);
        }

        for (text, runs) in docs.into_iter().filter(|(d, _)| d.contains("```")) {
            let segments = super::markdown::segments(
                text,
                &super::markdown::Settings {
                    heading_shift: 0,
                    heading_ids: false,
                    link: &|_| None,
                },
            );

            for segment in segments {
                if let super::markdown::Segment::Code {
                    info,
                    code,
                } = segment
                    && let Some(checked) = checked_program(&info, &code, runs)
                {
                    out.push(checked.text);
                }
            }
        }
    }

    out
}

/// The fence words that make a page's Jai block an editor: `editor` opts in, `fragment` opts
/// out, and on a book page every block is one unless it says `fragment`.
pub(super) fn is_editor(info: &str, book: bool) -> bool {
    let mut words = info.split([',', ' ']).filter(|w| !w.is_empty());

    if words.next() != Some("jai") {
        return false;
    }

    let words: Vec<&str> = words.collect();

    !words.contains(&"fragment") && (book || words.contains(&"editor"))
}

/// The block an editor fence describes, with the page's file and the fence's line for messages.
/// `editor` and `program=` are this site's words, not `jacket test`'s, so they are left out.
pub(super) fn page_block(info: &str, code: &str, (file, line): (&str, usize)) -> Block {
    let info = info
        .split([',', ' '])
        .filter(|w| !w.is_empty() && *w != "editor" && !w.starts_with("program="))
        .collect::<Vec<_>>()
        .join(",");
    let mut lines = vec![format!("```{info}")];

    lines.extend(code.lines().map(str::to_owned));
    lines.push("```".into());
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let (_, mut found) = doctest::fenced(&refs)
        .into_iter()
        .next()
        .expect("an editor fence is a Jai fence");

    found.file = PathBuf::from(file);
    found.line = u32::try_from(line).unwrap_or(0);
    found
}

/// The program file a fence shows part of: the `NAME` of a `program=NAME` word.
pub(super) fn program_name(info: &str) -> Option<&str> {
    info.split([',', ' '])
        .find_map(|w| w.strip_prefix("program="))
}

/// A block that shows part of a program: the whole program and the line (from zero) the block's
/// text starts on. It runs, and the language server reads it, as the whole program.
#[derive(Clone, Copy)]
pub(super) struct Part<'a> {
    pub program: &'a str,
    pub first: usize,
}

/// Where the text of a block (`shown`) is in `program`: the line, from zero, where its lines
/// appear as a run of the program's lines. An error when they don't, or when they appear more
/// than once, so a block names one place.
pub(super) fn locate(program: &str, shown: &str) -> Result<usize, String> {
    let lines: Vec<&str> = program.lines().collect();
    let want: Vec<&str> = shown.trim_end_matches('\n').lines().collect();

    if want.is_empty() {
        return Err("the block is empty".into());
    }

    let found: Vec<usize> = lines
        .windows(want.len())
        .enumerate()
        .filter(|(_, run)| *run == want.as_slice())
        .map(|(at, _)| at)
        .collect();

    match found[..] {
        [at] => Ok(at),
        [] => {
            let near = lines
                .iter()
                .position(|l| *l == want[0])
                .map(|at| format!(" (its first line is line {})", at + 1))
                .unwrap_or_default();

            Err(format!("its lines are not in the program{near}"))
        }
        _ => Err(format!(
            "its lines are in the program {} times; show more lines so it names one place",
            found.len()
        )),
    }
}

/// Why an editor block is shown without running it: `ignore`, `no_run`, or a block the browser
/// cannot run. Blocks meant to fail (`compile_fail`, `should_fail`) do run, to show the failure.
fn page_skip(block: &Block) -> Option<String> {
    if block.options.ignore {
        return Some("Not run: the example is marked ignore.".into());
    }

    if block.mode == Mode::NoRun {
        return Some("This one is only shown, not run.".into());
    }

    browser_skip(block).map(|reason| format!("Doesn't run in the browser ({reason})."))
}

/// The program an editor block runs while the site is built: the block's text as written, or the
/// whole program it shows part of, which must have a `main`. `None` for a block that is not run.
pub(super) fn page_program(
    block: &Block,
    part: Option<Part>,
) -> Option<Result<super::example_check::Program, String>> {
    if page_skip(block).is_some() {
        return None;
    }

    let label = format!("{}:{}", block.file.display(), block.line);

    if let Some(problem) = block.problems.first() {
        return Some(Err(format!("{label}: {problem}")));
    }

    let text = part.map_or(block.code.as_str(), |p| p.program);

    if !doctest::has_main(text) {
        return Some(Err(format!(
            "{label}: an editor block is a whole program with a `main`; mark a piece of one `fragment`"
        )));
    }

    Some(Ok(super::example_check::Program {
        label,
        text: text.to_owned(),
        timeout: block.options.timeout,
        expect_failure: matches!(block.mode, Mode::CompileFail | Mode::ShouldFail),
        lsp: true,
    }))
}

/// An editor block of a page: the code, its buttons, and the output it printed when the site was
/// built (`ran`), which a reader's own run replaces. A `compile_fail` block's output is coloured
/// as a diagnostic. What the language server said about the program when the site was built
/// colours its names, puts its inlay hints in the code and goes into the example's file for
/// hover.
///
/// A block that shows part of a program (`part`) carries the whole program in its markup, one
/// span per line with the lines outside the block hidden, so the page can show more of it; it
/// runs, and the server reads it, as the whole program.
pub(super) fn page_view(
    site: &Site,
    block: &Block,
    ran: Option<&super::example_check::Ran>,
    part: Option<Part>,
) -> Example {
    let code = block.code.trim_end();
    let program = part.map_or(code, |p| p.program);
    let first = part.map_or(0, |p| p.first);
    let count = code.split('\n').count();
    // What the language server said when the block ran, else what the type checker found.
    let known = ran
        .filter(|ran| !ran.roles.is_empty())
        .map(|ran| {
            let roles: Vec<(u32, u32, &str)> =
                ran.roles.iter().map(|r| (r.0, r.1, r.3.as_str())).collect();
            let hints: Vec<(u32, u32, &str)> =
                ran.hints.iter().map(|h| (h.0, h.1, h.2.as_str())).collect();

            highlight::Semantic::new(program, 0, &roles, &hints)
        })
        .or_else(|| site.known(&super::semantic::Checked::whole(program), program));
    let coloured = highlight::jai(program.trim_end(), &|_| None, known.as_ref());
    let shown = if part.is_some() {
        highlight::line_spans(&coloured, first..first + count)
    } else {
        coloured
    };
    let skipped = page_skip(block);
    // A block that cannot run is static code and is numbered like any other; the lines of a part
    // of a program are already cut apart, and CSS numbers the shown ones.
    let shown = if part.is_none() && (skipped.is_some() || !site.runtime) {
        numbered("jai", shown)
    } else {
        shown
    };
    // The text around the block: the program's lines before and after it.
    let (head, tail) = match part {
        None => (String::new(), String::new()),
        Some(p) => {
            let starts: Vec<usize> = std::iter::once(0)
                .chain(p.program.match_indices('\n').map(|(at, _)| at + 1))
                .collect();
            let at = |line: usize| starts.get(line).copied().unwrap_or(p.program.len());

            (
                p.program[..at(first)].to_owned(),
                p.program[at(first + count)..].to_owned(),
            )
        }
    };
    let around = Template {
        head,
        middle: String::new(),
        tail,
        wrapped: false,
        pad_blank: false,
    };
    let note = skipped.or_else(|| (!site.runtime).then(|| NO_RUNTIME.to_owned()));
    let id = note.is_none().then(|| {
        let mut parts = serde_json::json!({
            "run": template_json(&around),
            "open": template_json(&around),
            "playground": site.playground_href(),
        });

        if part.is_some() {
            parts["program"] = program.into();
        }

        if let Some(ran) = ran.filter(|r| !r.hovers.texts.is_empty()) {
            parts["hovers"] = serde_json::to_value(&ran.hovers).unwrap_or_default();
        }

        let parts = parts.to_string();

        // Blocks showing other parts of one program share its text but not their parts.
        let key = if part.is_some() {
            parts.clone()
        } else {
            block.code.clone()
        };

        site.add_example(&key, parts)
    });
    let playground_url = (page_skip(block).is_none() && site.has_playground()).then(|| {
        format!(
            "{}#code={}",
            site.playground_href(),
            base64url(part.map_or(block.code.as_str(), |p| p.program).as_bytes())
        )
    });
    let (output_label, output_html, output_failed) = match ran {
        None => (String::new(), String::new(), false),
        Some(ran) => {
            let text = ran.output.trim_end();
            let html = if block.mode == Mode::CompileFail {
                highlight::diagnostic(text)
            } else {
                escape(text)
            };
            let label = if ran.ok {
                "Ran"
            } else {
                "Failed"
            };

            (label.to_owned(), html, !ran.ok)
        }
    };

    // The numbers and the language server's messages for an editor: the page draws the messages
    // over the code before any server starts (see `editor-lsp.mjs`).
    let editable = id.is_some();
    let gutter = if editable {
        gutter(first, count)
    } else {
        String::new()
    };
    let marks = ran
        .filter(|_| editable)
        .map(|ran| marks_json(&ran.marks))
        .unwrap_or_default();
    let total = program.trim_end().split('\n').count();

    Example {
        plain: false,
        compact: false,
        code_html: shown,
        id,
        note,
        playground_url,
        output_label,
        output_html,
        output_failed,
        gutter,
        lone: count < 2,
        marks,
        first: part.map_or(0, |p| p.first + 1),
        above: first,
        below: part.map_or(0, |_| total.saturating_sub(first + count)),
    }
}

/// The code of a static block, cut into one `<span class="ln">` per line when the page should
/// number its lines: source code of more than one line. Shell sessions, console output,
/// diagnostics and plain text are not numbered, and neither is a single line. `lang` is the
/// fence's language, empty for Jai. Every static block goes through here, so this decides which
/// ones get numbers; `site.css` draws them from the spans (`pre.code > code > .ln`).
///
/// ```ignore
/// assert_eq!(numbered("jai", "a\nb".into()), "<span class=\"ln\">a\n</span><span class=\"ln\">b</span>");
/// assert_eq!(numbered("sh", "a\nb".into()), "a\nb");
/// ```
pub(super) fn numbered(lang: &str, html: String) -> String {
    let source = !matches!(
        lang,
        "sh" | "bash"
            | "shell"
            | "zsh"
            | "console"
            | "powershell"
            | "ps1"
            | "pwsh"
            | "diagnostic"
            | "text"
            | "txt"
            | "output"
    );

    if source && html.contains('\n') {
        highlight::line_spans(&html, 0..usize::MAX)
    } else {
        html
    }
}

/// The line numbers beside an editor's code: `count` lines from the program's line `first`
/// (from zero), numbered from 1.
fn gutter(first: usize, count: usize) -> String {
    (first + 1..=first + count)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The language server's messages about an example as the page carries them: an array of
/// `[line, character, end line, end character, severity, text]`, or nothing when there are none.
fn marks_json(marks: &[super::example_check::Mark]) -> String {
    if marks.is_empty() {
        return String::new();
    }

    serde_json::to_string(marks).unwrap_or_default()
}

/// The file name an example program is stored under: a digest of its text.
pub(super) fn program_id(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_url_has_no_padding() {
        assert_eq!(base64url(b"hi"), "aGk");
        assert_eq!(base64url(b"\xfb\xff"), "-_8");
        assert_eq!(base64url(b"abc"), "YWJj");
    }

    #[test]
    fn an_editor_numbers_the_lines_it_shows() {
        assert_eq!(gutter(0, 1), "1");
        assert_eq!(gutter(0, 4), "1\n2\n3\n4");
        assert_eq!(gutter(73, 2), "74\n75");
    }

    #[test]
    fn static_source_of_several_lines_is_cut_into_numbered_lines() {
        let two = "<span class=\"k\">a</span>\nb";
        let cut = numbered("jai", two.into());

        assert_eq!(
            cut,
            "<span class=\"ln\"><span class=\"k\">a</span>\n</span><span class=\"ln\">b</span>"
        );
        assert_eq!(numbered("toml", two.into()), cut);
        assert_eq!(numbered("", two.into()), cut);
        assert_eq!(numbered("jai", "one".into()), "one");

        for lang in ["sh", "bash", "console", "pwsh", "diagnostic", "text"] {
            assert_eq!(numbered(lang, two.into()), two, "{lang}");
        }
    }

    #[test]
    fn a_block_is_found_in_its_program_by_its_lines() {
        let program =
            "#import \"Basic\";\n\nmain :: () {\n    print(\"a\");\n    print(\"a\");\n}\n";

        assert_eq!(locate(program, "main :: () {\n    print(\"a\");\n"), Ok(2));
        assert_eq!(locate(program, "}"), Ok(5));
        let twice = locate(program, "    print(\"a\");").unwrap_err();

        assert!(twice.contains("2 times"), "{twice}");
        let missing = locate(program, "main :: () {\n    print(\"b\");").unwrap_err();

        assert!(missing.contains("line 3"), "{missing}");
    }

    #[test]
    fn a_page_carries_the_servers_messages_in_compact_form_and_none_when_there_are_none() {
        use super::super::example_check::{Mark, NoteMark};

        assert_eq!(marks_json(&[]), "");
        let marks = [
            Mark(
                2,
                13,
                2,
                17,
                1,
                "type mismatch: expected `s64`".into(),
                vec![],
            ),
            Mark(
                0,
                0,
                0,
                15,
                2,
                "unused import \"Basic\"\nremove it".into(),
                vec![],
            ),
            Mark(
                1,
                4,
                1,
                8,
                1,
                "no member `name`".into(),
                vec![NoteMark(
                    5,
                    0,
                    5,
                    9,
                    "called here".into(),
                    "main.jai".into(),
                )],
            ),
        ];
        let json = marks_json(&marks);

        assert_eq!(
            json,
            r#"[[2,13,2,17,1,"type mismatch: expected `s64`"],[0,0,0,15,2,"unused import \"Basic\"\nremove it"],[1,4,1,8,1,"no member `name`",[[5,0,5,9,"called here","main.jai"]]]]"#
        );
        // The page's marks read back as they were written, with or without notes.
        assert_eq!(serde_json::from_str::<Vec<Mark>>(&json).unwrap(), marks);
    }

    #[test]
    fn fence_options_decide_the_browser() {
        let b = block("jai,skip_on(wasm)", "x := 1;\n", ("a.jai", 3), &[]).unwrap();

        assert!(browser_skip(&b).is_some());
        let b = block("jai", "x := 1;\n", ("a.jai", 3), &[]).unwrap();

        assert!(browser_skip(&b).is_none());
        let notes = [r#"skip_on(.WASM, reason = "no threads")"#.to_owned()];
        let b = block("jai", "x := 1;\n", ("a.jai", 3), &notes).unwrap();

        assert!(browser_skip(&b).is_some());
        assert!(block("text", "x", ("a.jai", 3), &[]).is_none());
    }
}
