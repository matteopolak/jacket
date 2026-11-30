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
        highlight::jai(code.trim_end(), &|name| site.call_link(module, name))
    } else {
        highlight::other(lang, code.trim_end()).unwrap_or_else(|| escape(code.trim_end()))
    };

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
        marks: String::new(),
    }
}

/// A fenced block of a doc comment: an example with buttons when it is ```` ```jai ````, else
/// plain code. `file` and `line` say where the comment is, for the program's header.
pub(super) fn view(
    site: &Site,
    module: &Module,
    (file, line): (&str, usize),
    (info, code): (&str, &str),
    compact: bool,
) -> Example {
    let Some(block) = block(info, code, (file, line), &module.test_notes) else {
        return plain_code(site, module, info, code);
    };
    let shown = highlight::jai(code.trim_end(), &|name| site.call_link(module, name));
    let skipped = why_not_run(&block);
    let text = skipped
        .is_none()
        .then(|| doctest::generate(&block, module.import_name()).0);

    if let Some(text) = &text {
        site.add_runnable(
            &program_id(text),
            super::example_check::Program {
                label: format!("{}:{}", block.file.display(), block.line),
                text: text.clone(),
                timeout: block.options.timeout,
                expect_failure: false,
            },
        );
    }

    let note = skipped.or_else(|| (!site.runtime).then(|| NO_RUNTIME.to_owned()));
    let program = text.filter(|_| note.is_none()).map(|text| {
        let parts = serde_json::json!({
            "run": template_json(&doctest::generate_template(&block, module.import_name())),
            "open": standalone_ok(&block, module.import_name())
                .then(|| template_json(&doctest::standalone_template(&block, module.import_name()))),
            "playground": site.playground_href(),
        });
        site.add_example(&text, parts.to_string())
    });
    let standalone = (standalone_ok(&block, module.import_name()) && site.has_playground())
        .then(|| doctest::standalone(&block, module.import_name()))
        .flatten()
        .map(|text| {
            format!(
                "{}#code={}",
                site.playground_href(),
                base64url(text.as_bytes())
            )
        });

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
        gutter: String::new(),
        marks: String::new(),
    }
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
pub(super) fn page_block(info: &str, code: &str, (file, line): (&str, usize)) -> Block {
    let info = info
        .split([',', ' '])
        .filter(|w| !w.is_empty() && *w != "editor")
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

/// The program an editor block runs while the site is built: the block's text as written, which
/// must be a whole program with a `main`. `None` for a block that is not run.
pub(super) fn page_program(block: &Block) -> Option<Result<super::example_check::Program, String>> {
    if page_skip(block).is_some() {
        return None;
    }

    let label = format!("{}:{}", block.file.display(), block.line);

    if let Some(problem) = block.problems.first() {
        return Some(Err(format!("{label}: {problem}")));
    }

    if !doctest::has_main(&block.code) {
        return Some(Err(format!(
            "{label}: an editor block is a whole program with a `main`; mark a piece of one `fragment`"
        )));
    }

    Some(Ok(super::example_check::Program {
        label,
        text: block.code.clone(),
        timeout: block.options.timeout,
        expect_failure: matches!(block.mode, Mode::CompileFail | Mode::ShouldFail),
    }))
}

/// An editor block of a page: the code, its buttons, and the output it printed when the site was
/// built (`ran`), which a reader's own run replaces. A `compile_fail` block's output is coloured
/// as a diagnostic.
pub(super) fn page_view(
    site: &Site,
    block: &Block,
    ran: Option<&super::example_check::Ran>,
) -> Example {
    let code = block.code.trim_end();
    let shown = highlight::jai(code, &|_| None);
    let skipped = page_skip(block);
    let whole = Template {
        head: String::new(),
        middle: String::new(),
        tail: String::new(),
        wrapped: false,
        pad_blank: false,
    };
    let note = skipped.or_else(|| (!site.runtime).then(|| NO_RUNTIME.to_owned()));
    let id = note.is_none().then(|| {
        let parts = serde_json::json!({
            "run": template_json(&whole),
            "open": template_json(&whole),
            "playground": site.playground_href(),
        });
        site.add_example(&block.code, parts.to_string())
    });
    let playground_url = (page_skip(block).is_none() && site.has_playground()).then(|| {
        format!(
            "{}#code={}",
            site.playground_href(),
            base64url(block.code.as_bytes())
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
        gutter(code)
    } else {
        String::new()
    };
    let marks = ran
        .filter(|_| editable)
        .map(|ran| marks_json(&ran.marks))
        .unwrap_or_default();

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
        marks,
    }
}

/// The line numbers beside an editor's code, one per line of it as the editor shows it.
fn gutter(code: &str) -> String {
    (1..=code.split('\n').count())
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
        assert_eq!(gutter("main :: () {}"), "1");
        assert_eq!(gutter("a\nb\n\nc"), "1\n2\n3\n4");
    }

    #[test]
    fn a_page_carries_the_servers_messages_in_compact_form_and_none_when_there_are_none() {
        use super::super::example_check::Mark;

        assert_eq!(marks_json(&[]), "");
        let marks = [
            Mark(2, 13, 2, 17, 1, "type mismatch: expected `s64`".into()),
            Mark(0, 0, 0, 15, 2, "unused import \"Basic\"\nremove it".into()),
        ];

        assert_eq!(
            marks_json(&marks),
            r#"[[2,13,2,17,1,"type mismatch: expected `s64`"],[0,0,0,15,2,"unused import \"Basic\"\nremove it"]]"#
        );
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
