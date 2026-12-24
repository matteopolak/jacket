use std::path::Path;
use std::sync::LazyLock;

use super::*;

/// The changed lines without where in each the change is.
fn marked_lines(text: &str, edits: &[(usize, usize, String)]) -> Vec<(String, char, String)> {
    changed_lines(text, &LineIndex::new(text), edits)
        .into_iter()
        .map(|(n, mark, code, _)| (n, mark, code))
        .collect()
}

const SOURCE: &str = "main :: () {\n    counter := 1;\n    print(\"%\\n\", countr);\n}\n";

/// The file `name` as a path that lives for the whole test run, so labels can borrow it.
fn static_path(name: &str) -> &'static SourcePath {
    static PATHS: LazyLock<[SourcePath; 4]> =
        LazyLock::new(|| ["u.jai", "other.jai", "m.jai", "l.jai"].map(SourcePath::from));

    PATHS
        .iter()
        .find(|path| path.as_file() == Some(Path::new(name)))
        .expect("a path listed in `static_path`")
}

fn label<'a>(text: &'a str, needle: &str, message: Option<&str>) -> Label<'a> {
    let start = text.find(needle).unwrap();

    Label {
        path: static_path("u.jai"),
        text,
        start,
        end: start + needle.len(),
        message: message.map(str::to_string),
        lines: None,
    }
}

fn unknown_name() -> Report<'static> {
    let primary = label(SOURCE, "countr)", Some("not found in this scope"));
    let at = primary.start;
    let mut report = Report::new(Code::UnknownIdentifier, "unknown identifier `countr`");

    report.primary = Some(Label {
        end: at + 6,
        ..primary
    });
    report.help.push(Help {
        message: "a similar name exists: `counter`".into(),
        fix: Some(Fix {
            text: SOURCE,
            edits: vec![(at, at + 6, "counter".into())],
            lines: None,
        }),
    });
    report.notes.push("names are case-sensitive".into());
    report
}

const ASCII_STYLE: Style = Style {
    layout: Layout::Ascii,
    color: false,
};

const UNICODE_STYLE: Style = Style {
    layout: Layout::Unicode,
    color: false,
};

/// A lint finding shows its rule where other diagnostics show their code.
#[test]
fn a_lint_finding_is_named_by_its_rule() {
    let mut report = unknown_name();

    report.code = Code::LintFinding;
    report.severity = Code::LintFinding.severity();
    report.name = Some("magic_number");
    let text = report.render_with(Style::PLAIN);

    assert!(
        text.starts_with("u.jai:3:18: warning[magic_number]: unknown identifier"),
        "{text}"
    );
}

#[test]
fn control_characters_of_the_source_are_drawn_not_sent_to_the_terminal() {
    let source = "x := y; // \x1b]0;title\x07 \u{9b}31m\0\x7f\n";
    let mut report = Report::new(Code::UnknownIdentifier, "unknown identifier `\x1b`");

    report.primary = Some(label(source, "y;", Some("\x1b[31m")));
    report.notes.push("a\x1bb".into());
    report.help.push(Help {
        message: "c\rd".into(),
        fix: None,
    });

    for style in [Style::PLAIN, ASCII_STYLE, UNICODE_STYLE] {
        let text = report.render_with(style);

        assert!(
            !text.contains(|c: char| c.is_control() && c != '\n'),
            "{text:?}"
        );
        assert!(text.contains("//\u{20}\u{241b}]0;title\u{2407} \u{fffd}31m\u{2400}\u{2421}"));
    }
}

#[test]
fn plain_compact_is_the_long_standing_layout() {
    let text = unknown_name().render_with(Style::PLAIN);

    assert_eq!(
        text,
        "u.jai:3:18: error[unknown-identifier]: unknown identifier `countr`\n\
         \x20       print(\"%\\n\", countr);\n\
         \x20                    ^^^^^^\n\
         note: names are case-sensitive\n\
         help: a similar name exists: `counter`\n"
    );
}

#[test]
fn msvc_layout_is_one_located_line_per_item_and_never_coloured() {
    let style = Style {
        layout: Layout::Msvc,
        color: true,
    };

    assert_eq!(
        unknown_name().render_with(style),
        "u.jai(3,18): error[unknown-identifier]: unknown identifier `countr`\n\
         u.jai(3,18): note: names are case-sensitive\n\
         u.jai(3,18): note: help: a similar name exists: `counter`\n"
    );
    let bare = Report::new(Code::TypeMismatch, "no place").render_with(style);

    assert_eq!(bare, "error[type-mismatch]: no place\n");
}

#[test]
fn ascii_block_has_line_numbers_context_labels_and_the_fix() {
    let text = unknown_name().render_with(ASCII_STYLE);

    assert_eq!(
        text,
        "error[unknown-identifier]: unknown identifier `countr`\n\
         \x20 --> u.jai:3:18\n\
         \x20  |\n\
         \x202 |     counter := 1;\n\
         \x203 |     print(\"%\\n\", countr);\n\
         \x20  |                  ^^^^^^ not found in this scope\n\
         \x204 | }\n\
         \x20  |\n\
         help: a similar name exists: `counter`\n\
         \x20  |\n\
         \x203 ~     print(\"%\\n\", counter);\n\
         \x20  |\n\
         \x20  = note: names are case-sensitive\n"
    );
}

#[test]
fn unicode_block_draws_boxes() {
    let text = unknown_name().render_with(UNICODE_STYLE);

    assert_eq!(
        text,
        "error[unknown-identifier]: unknown identifier `countr`\n\
         \x20  ╭─[u.jai:3:18]\n\
         \x202 │     counter := 1;\n\
         \x203 │     print(\"%\\n\", countr);\n\
         \x20  ·                  ━━━━━━ not found in this scope\n\
         \x204 │ }\n\
         \x20  ╰─\n\
         help: a similar name exists: `counter`\n\
         \x20  │\n\
         \x203 ~     print(\"%\\n\", counter);\n\
         \x20  │\n\
         \x20  = note: names are case-sensitive\n"
    );
}

#[test]
fn colour_marks_severity_gutter_and_labels() {
    let text = unknown_name().render_with(Style {
        layout: Layout::Unicode,
        color: true,
    });

    assert!(
        text.starts_with("\x1b[1;31merror[unknown-identifier]\x1b[0m\x1b[1m: unknown identifier"),
        "{text}"
    );
    assert!(text.contains("\x1b[34m│\x1b[0m"), "{text}");
    assert!(text.contains("\x1b[1;31m━━━━━━\x1b[0m"), "{text}");
    assert!(!unknown_name().render_with(UNICODE_STYLE).contains('\x1b'));
}

#[test]
fn secondary_labels_and_other_files() {
    let source = "x: int = 1;\nmain :: () {\n    x = \"text\";\n}\n";
    let mut report = Report::new(
        Code::TypeMismatch,
        "type mismatch: expected `int`, found `string`",
    );

    report.primary = Some(label(source, "\"text\"", Some("this is a `string`")));
    report
        .secondary
        .push(label(source, "int", Some("`x` is declared as `int` here")));
    let mut other = label("helper :: () {}\n", "helper", Some("also here"));

    other.path = static_path("other.jai");
    report.secondary.push(other);
    let text = report.render_with(ASCII_STYLE);

    assert_eq!(
        text,
        "error[type-mismatch]: type mismatch: expected `int`, found `string`\n\
         \x20 --> u.jai:3:9\n\
         \x20  |\n\
         \x201 | x: int = 1;\n\
         \x20  |    --- `x` is declared as `int` here\n\
         \x202 | main :: () {\n\
         \x203 |     x = \"text\";\n\
         \x20  |         ^^^^^^ this is a `string`\n\
         \x204 | }\n\
         \x20  |\n\
         \x20 ::: other.jai:1:1\n\
         \x20  |\n\
         \x201 | helper :: () {}\n\
         \x20  | ------ also here\n\
         \x20  |\n"
    );
    // The plain compact layout keeps one item per place.
    let plain = report.render_with(Style::PLAIN);

    assert!(
        plain.contains("u.jai:1:4: note: `x` is declared as `int` here\n"),
        "{plain}"
    );
}

#[test]
fn another_files_header_names_its_topmost_label() {
    let mut report = Report::new(Code::TypeMismatch, "mismatch");

    report.primary = Some(label(SOURCE, "countr)", None));
    let text = "a :: 1;\nb :: 2;\nc :: 3;\n";
    // Pushed outermost first, as a call chain is: the later line comes before the earlier.
    let mut late = label(text, "c ::", Some("late"));
    let mut early = label(text, "a ::", Some("early"));

    late.path = static_path("other.jai");
    early.path = static_path("other.jai");
    report.secondary.push(late);
    report.secondary.push(early);
    let shown = report.render_with(ASCII_STYLE);

    assert!(shown.contains("::: other.jai:1:1\n"), "{shown}");
}

#[test]
fn multi_line_spans_get_a_connector() {
    let source = "f :: () {\n    a := 1;\n    b := 2;\n}\nmain :: () {}\n";
    let mut report = Report::new(Code::DeprecatedBacktick, "`f` is never used");
    let start = 0;
    let end = source.find("}\n").unwrap() + 1;

    report.primary = Some(Label {
        path: static_path("m.jai"),
        text: source,
        start,
        end,
        message: Some("this procedure".into()),
        lines: None,
    });
    let text = report.render_with(UNICODE_STYLE);

    assert_eq!(
        text,
        "warning[deprecated-backtick]: `f` is never used\n\
         \x20  ╭─[m.jai:1:1]\n\
         \x201 │ ╭ f :: () {\n\
         \x202 │ │     a := 1;\n\
         \x203 │ │     b := 2;\n\
         \x204 │ │ }\n\
         \x20  · ╰── this procedure\n\
         \x205 │   main :: () {}\n\
         \x20  ╰─\n"
    );
    let ascii = report.render_with(ASCII_STYLE);

    assert!(ascii.contains(" 1 | / f :: () {\n"), "{ascii}");
    assert!(ascii.contains("   | \\__ this procedure\n"), "{ascii}");
}

#[test]
fn long_spans_show_their_edges_and_long_lines_are_cut() {
    let mut source = String::from("f :: () {\n");

    for i in 0..20 {
        source += &format!("    x{i} := {i};\n");
    }

    source += "}\n";
    let mut report = Report::new(Code::TypeMismatch, "long");

    report.primary = Some(Label {
        path: static_path("l.jai"),
        text: &source,
        start: 0,
        end: source.len() - 1,
        message: None,
        lines: None,
    });
    let text = report.render_with(ASCII_STYLE);

    assert!(text.contains("\n   ...\n"), "{text}");
    assert!(!text.contains("x10"), "{text}");
    assert!(text.contains("x19"), "{text}");

    let long = format!("x := {}needle{};\n", "a".repeat(200), "b".repeat(200));
    let mut report = Report::new(Code::TypeMismatch, "cut");

    report.primary = Some(label(&long, "needle", None));
    let text = report.render_with(UNICODE_STYLE);
    let line = text.lines().find(|l| l.contains("needle")).unwrap();

    assert!(line.chars().count() < 150, "{line}");
    assert!(line.contains('…'), "{line}");
    let marks = text.lines().find(|l| l.contains('━')).unwrap();

    assert_eq!(
        marks.find('━').map(|i| marks[..i].chars().count()),
        line.find("needle").map(|i| line[..i].chars().count())
    );
}

#[test]
fn tabs_are_expanded_outside_the_plain_layout() {
    let source = "main :: () {\n\tx := y;\n}\n";
    let mut report = Report::new(Code::TypeMismatch, "unknown identifier `y`");

    report.primary = Some(label(source, "y;", None));
    report.primary.as_mut().unwrap().end -= 1;
    let text = report.render_with(ASCII_STYLE);

    assert!(
        text.contains(" 2 |     x := y;\n   |          ^\n"),
        "{text}"
    );
    let plain = report.render_with(Style::PLAIN);

    assert!(plain.contains("    \tx := y;\n    \t     ^\n"), "{plain}");
}

#[test]
fn reports_without_a_place() {
    let report = Report::new(Code::TypeMismatch, "file `nope.jai` does not exist")
        .help("did you mean `nop.jai`?");

    for style in [Style::PLAIN, ASCII_STYLE, UNICODE_STYLE] {
        assert_eq!(
            report.render_with(style),
            "error[type-mismatch]: file `nope.jai` does not exist\nhelp: did you mean `nop.jai`?\n"
        );
    }
}

#[test]
fn detection_follows_terminal_flags_and_environment() {
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
        }
    };
    let utf8 = env(&[("LANG", "en_US.UTF-8"), ("TERM", "xterm-256color")]);
    let auto = ColorChoice::Auto;

    // Pipes: the plain layout, no colour.
    assert_eq!(detect_with(auto, false, utf8), Style::PLAIN);
    // A UTF-8 terminal.
    assert_eq!(
        detect_with(auto, true, utf8),
        Style {
            layout: Layout::Unicode,
            color: true
        }
    );
    // No UTF-8 locale: ASCII.
    assert_eq!(
        detect_with(auto, true, env(&[("TERM", "xterm")])).layout,
        Layout::Ascii
    );
    // NO_COLOR, whatever its value; --color always wins over it.
    assert!(!detect_with(auto, true, env(&[("NO_COLOR", ""), ("TERM", "xterm")])).color);
    assert!(detect_with(ColorChoice::Always, false, env(&[("NO_COLOR", "1")])).color);
    assert!(!detect_with(ColorChoice::Never, true, utf8).color);
    // Forcing colour into a pipe.
    assert!(detect_with(auto, false, env(&[("FORCE_COLOR", "1")])).color);
    assert!(detect_with(auto, false, env(&[("CLICOLOR_FORCE", "1")])).color);
    assert!(!detect_with(auto, false, env(&[("FORCE_COLOR", "0")])).color);
    // A dumb terminal.
    assert_eq!(
        detect_with(auto, true, env(&[("TERM", "dumb")])),
        Style::PLAIN
    );
    // The layout override.
    assert_eq!(
        detect_with(auto, false, env(&[("JAIC_DIAGNOSTICS", "unicode")])).layout,
        Layout::Unicode
    );
    assert_eq!(
        detect_with(
            auto,
            true,
            env(&[("JAIC_DIAGNOSTICS", "plain"), ("LANG", "C.UTF-8")])
        )
        .layout,
        Layout::Plain
    );
    assert_eq!(ColorChoice::parse("sometimes"), None);
}

#[test]
fn reports_from_text_split_help_and_note_lines() {
    let report = Report::from_text(
        Code::CliFailure,
        "linking failed\nld: oops\nhelp: install it\nnote: why\n",
    );

    assert_eq!(report.message, "linking failed\nld: oops");
    assert_eq!(report.help.len(), 1);
    assert_eq!(report.help[0].message, "install it");
    assert_eq!(report.notes, ["why"]);
    assert_eq!(
        report.render_with(Style::PLAIN),
        "error[cli-failure]: linking failed\nld: oops\nnote: why\nhelp: install it\n"
    );
}

/// `with_style` applies to its own thread and ends with the closure; another thread keeps the
/// process-wide style meanwhile.
#[test]
fn scoped_style_stays_on_its_thread() {
    let unicode = Style {
        layout: Layout::Unicode,
        color: true,
    };
    let global = style();

    with_style(unicode, || {
        assert_eq!(style(), unicode);
        assert_eq!(std::thread::spawn(style).join().unwrap(), global);
        assert!(unknown_name().render().contains('\x1b'));
    });
    assert_eq!(style(), global);
}

/// Fix previews omit unchanged boundaries and retain each side's line numbers.
#[test]
fn fix_diff_omits_unchanged_lines() {
    for newline in ["\n", "\r\n"] {
        let text = ["keep;", "dead;", "stay;", "old;", "end;"].join(newline);
        let dead = text.find("dead;").unwrap();
        let old = text.find("old;").unwrap();
        let edits = [
            (dead - newline.len(), dead + 5, String::new()),
            (old, old + 4, "new;".into()),
        ];

        assert_eq!(
            marked_lines(&text, &edits),
            vec![
                ("2".into(), '-', "dead;".into()),
                ("3".into(), '~', "new;".into()),
            ]
        );
    }

    let text = "keep;\ndead;";

    assert_eq!(
        marked_lines(text, &[(5, text.len(), String::new())]),
        vec![("2".into(), '-', "dead;".into())]
    );
}

#[test]
fn fix_diff_handles_inline_insertions_and_blank_lines() {
    let cases = [
        (
            "a\nb\nc",
            vec![(0, 5, "A\nc\nb".into())],
            vec![("1", '~', "A"), ("2", '~', "c"), ("3", '~', "b")],
        ),
        ("a;", vec![(2, 2, "\n".into())], vec![("1", '~', "a;")]),
        (
            "a; dead; b;",
            vec![(3, 9, String::new())],
            vec![("1", '~', "a; b;")],
        ),
        (
            "a;\nb;",
            vec![(3, 3, "new;\n".into())],
            vec![("2", '+', "new;")],
        ),
        (
            "a;\n\nb;",
            vec![(3, 4, String::new())],
            vec![("2", '-', "")],
        ),
        (
            "dead;",
            vec![(0, 5, String::new())],
            vec![("1", '-', "dead;")],
        ),
        (
            "a;\nb;",
            vec![(3, 5, String::new())],
            vec![("2", '-', "b;")],
        ),
    ];

    for (text, edits, expected) in cases {
        assert_eq!(
            marked_lines(text, &edits),
            expected
                .into_iter()
                .map(|(n, mark, text)| (n.into(), mark, text.into()))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn warning_fix_deletion_marker_is_red() {
    let mut report = unknown_name();

    report.severity = Severity::Warning;
    let start = SOURCE.find("    counter").unwrap();
    let end = SOURCE[start..].find('\n').unwrap() + start + 1;

    report.help[0].fix.as_mut().unwrap().edits = vec![(start, end, String::new())];
    let text = report.render_with(Style {
        layout: Layout::Ascii,
        color: true,
    });

    assert!(text.contains("\x1b[1;33mwarning"), "{text}");
    assert!(text.contains("\x1b[31m-\x1b[0m"), "{text}");
}

/// Source lines and fix lines are coloured by token; the underlines and the text around the
/// code keep their own colours.
#[test]
fn colour_highlights_the_code_lines() {
    let source = "main :: () {\n    n: int = 1; // count\n    print(\"%\", nn);\n}\n";
    let primary = label(source, "nn)", Some("not found"));
    let at = primary.start;
    let mut report = Report::new(Code::UnknownIdentifier, "unknown identifier `nn`");

    report.primary = Some(Label {
        end: at + 2,
        ..primary
    });
    report.help.push(Help {
        message: "a similar name exists: `n`".into(),
        fix: Some(Fix {
            text: source,
            edits: vec![(at, at + 2, "n".into())],
            lines: None,
        }),
    });
    report.notes.push("names are case-sensitive".into());

    let text = report.render_with(Style {
        layout: Layout::Unicode,
        color: true,
    });
    let g = "\x1b[34m";
    let r = "\x1b[0m";

    assert!(
        text.contains(&format!(
            "{g} 2{r} {g}│{r}     n: \x1b[36mint\x1b[0m = \x1b[33m1\x1b[0m; \x1b[90m// count\x1b[0m\n"
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "{g} 3{r} {g}│{r}     print(\x1b[32m\"%\"\x1b[0m, nn);\n"
        )),
        "{text}"
    );
    assert!(
        text.contains("\x1b[1;31m━━\x1b[0m \x1b[1;31mnot found\x1b[0m"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "{g} 3{r} {g}~{r}     print(\x1b[32m\"%\"\x1b[0m, n);"
        )),
        "{text}"
    );

    // Without colour the text is the same as ever.
    let plain = report.render_with(UNICODE_STYLE);

    assert!(!plain.contains('\x1b'));
    assert!(plain.contains("│     n: int = 1; // count\n"), "{plain}");
}

/// A line inside a block comment that began on an earlier line is coloured as a comment.
#[test]
fn colour_continues_a_block_comment_from_an_earlier_line() {
    let source = "main :: () {\n    /* start\n       while x := 1;\n    end */ n := nn;\n}\n";
    let primary = label(source, "while", Some("here"));
    let mut report = Report::new(Code::UnknownIdentifier, "unknown identifier");

    report.primary = Some(Label {
        end: primary.start + 5,
        ..primary
    });
    let text = report.render_with(Style {
        layout: Layout::Unicode,
        color: true,
    });

    assert!(
        text.contains("\x1b[90m       while x := 1;\x1b[0m"),
        "{text}"
    );
    assert!(!text.contains("\x1b[35mwhile"), "{text}");
}

/// With links on, each file name in a terminal layout is an OSC 8 link to the absolute file;
/// with them off, or in the MSVC layout, there are no escape codes in the name.
#[test]
fn file_names_link_to_the_file_only_when_links_are_on() {
    let link = |text: &str| hyperlink(&file_url(Path::new("u.jai")), text);

    for style in [ASCII_STYLE, UNICODE_STYLE] {
        let plain = with_hyperlinks(false, || unknown_name().render_with(style));
        let linked = with_hyperlinks(true, || unknown_name().render_with(style));

        assert!(!plain.contains('\x1b'), "{plain}");
        assert!(
            linked.contains(&format!("{}:3:18", link("u.jai"))),
            "{linked}"
        );
        assert_eq!(linked.replace(&link("u.jai"), "u.jai"), plain);
    }

    let msvc = Style {
        layout: Layout::Msvc,
        color: false,
    };

    assert!(!with_hyperlinks(true, || unknown_name().render_with(msvc)).contains('\x1b'));
}

#[test]
fn compact_names_link_too() {
    let text = with_hyperlinks(true, || unknown_name().render_with(Style::PLAIN));

    assert!(
        text.starts_with(&hyperlink(&file_url(Path::new("u.jai")), "u.jai")),
        "{text}"
    );
}

/// Links need a terminal that shows colour; `NO_COLOR` or a pipe keep the text plain.
#[test]
fn links_follow_the_terminal_and_colour() {
    let none = |_: &str| None;
    let style = |color| Style {
        layout: Layout::Unicode,
        color,
    };

    assert!(hyperlinks_with(style(true), true, none));
    assert!(!hyperlinks_with(style(false), true, none));
    assert!(!hyperlinks_with(style(true), false, none));
    assert!(!hyperlinks_with(Style::PLAIN, true, none));
    assert!(!hyperlinks_with(style(true), true, |k| (k == "TERM").then(|| "linux".into())));

    let no_color = |k: &str| (k == "NO_COLOR").then(|| "1".to_string());
    let detected = detect_with(ColorChoice::Auto, true, no_color);

    assert!(!hyperlinks_with(detected, true, no_color));
}

#[test]
fn file_urls_are_absolute_and_escaped() {
    let url = file_url(Path::new("/work/my app/\u{e9}.jai"));

    assert!(url.starts_with("file:///"), "{url}");
    assert!(url.ends_with("/my%20app/%C3%A9.jai"), "{url}");
}

/// A 300-character line with `name` at the character `at`.
fn long_line(at: usize, name: &str) -> String {
    let mut line = "a".repeat(at);

    line.push_str(name);
    line.push_str(&"b".repeat(300 - at - name.len()));
    line
}

fn error_on<'a>(text: &'a str, needle: &str) -> Report<'a> {
    let mut report = Report::new(Code::UnknownIdentifier, "no");

    report.primary = Some(label(text, needle, None));
    report
}

/// The source line and the underline of a plain report, without their indent.
fn snippet_of(report: &Report, width: Option<usize>) -> (String, String) {
    let text = with_width(width, || report.render_with(Style::PLAIN));
    let mut lines = text
        .lines()
        .skip_while(|line| !line.starts_with("u.jai"))
        .skip(1);
    let source = lines.next().unwrap()[4..].to_string();

    (source, lines.next().unwrap()[4..].to_string())
}

/// The underline is under `name`, and the line is no wider than `width`.
fn assert_under(source: &str, carets: &str, name: &str, width: usize) {
    let column = carets.find('^').unwrap();

    assert!(source.chars().count() <= width, "{source}");
    assert_eq!(
        &source[column..column + name.len()],
        name,
        "{source}\n{carets}"
    );
    assert_eq!(carets.trim().len(), name.len(), "{carets}");
}

#[test]
fn a_long_line_is_cut_around_a_span_wherever_it_is() {
    for (at, starts_cut, ends_cut) in [(2, false, true), (150, true, true), (295, true, false)] {
        let line = long_line(at, "NAME");
        let (source, carets) = snippet_of(&error_on(&line, "NAME"), None);

        assert_under(&source, &carets, "NAME", 200);
        assert_eq!(source.starts_with("..."), starts_cut, "{source}");
        assert_eq!(source.ends_with("..."), ends_cut, "{source}");
    }
}

#[test]
fn the_window_follows_the_terminal_and_counts_the_indent() {
    let line = long_line(150, "NAME");
    let (source, carets) = snippet_of(&error_on(&line, "NAME"), Some(60));

    // Four columns of indent.
    assert_under(&source, &carets, "NAME", 56);
}

#[test]
fn a_line_that_fits_is_printed_as_it_is() {
    // With no terminal, up to what someone may have written by hand.
    for (length, width) in [(120, Some(124)), (120, None), (200, None)] {
        let line = "x".repeat(length - 4) + "NAME";
        let (source, _) = snippet_of(&error_on(&line, "NAME"), width);

        assert_eq!(source, line);
    }
}

#[test]
fn an_underline_longer_than_the_window_is_cut() {
    let line = "f(".to_string() + &"x".repeat(300) + ")";
    let (source, carets) = snippet_of(&error_on(&line, &line[2..302]), None);

    assert!(
        source.chars().count() <= 200 && source.ends_with("..."),
        "{source}"
    );
    assert_eq!(carets.len(), source.len() - 3, "{carets}");
}

#[test]
fn a_note_window_starts_at_the_name() {
    let line = long_line(150, "NAME");
    let mut report = Report::new(Code::UnknownIdentifier, "no");
    let mut note = label(&line, "NAME", None);

    note.message = Some("declared here".into());
    report.secondary.push(note);
    let (source, carets) = snippet_of(&report, None);

    assert!(source.starts_with("...NAMEbbb"), "{source}");
    assert_eq!(carets.find('^'), Some(3), "{carets}");
}

#[test]
fn a_cut_line_keeps_its_tabs_and_counts_characters() {
    let line = "\t".to_string() + &"é".repeat(200) + "\tNAME" + &"ü".repeat(200);
    let (source, carets) = snippet_of(&error_on(&line, "NAME"), None);
    let column = carets.chars().position(|c| c == '^').unwrap();
    let under: String = source.chars().skip(column).take(4).collect();

    assert!(source.chars().count() <= 200, "{source}");
    assert_eq!(under, "NAME", "{source}\n{carets}");
    assert!(carets.contains('\t'), "{carets:?}");
}

#[test]
fn the_drawn_layouts_cut_the_same_way() {
    let line = long_line(150, "NAME");

    for (style, mark) in [(ASCII_STYLE, '^'), (UNICODE_STYLE, '━')] {
        let text = with_width(Some(60), || error_on(&line, "NAME").render_with(style));
        let lines: Vec<&str> = text.lines().collect();
        let at = lines.iter().position(|l| l.contains(mark)).unwrap();
        let column = lines[at].chars().position(|c| c == mark).unwrap();
        let under: String = lines[at - 1].chars().skip(column).take(4).collect();

        assert!(lines[at - 1].chars().count() <= 60, "{text}");
        assert_eq!(under, "NAME", "{text}");
    }
}

#[test]
fn a_note_window_keeps_the_name_a_declaration_header_starts_after() {
    let line = "query :: (".to_string() + &"x".repeat(300) + ")";
    let mut report = Report::new(Code::UnknownIdentifier, "no");
    let mut note = label(&line, &line[9..], None);

    note.message = Some("declared here".into());
    report.secondary.push(note);
    let (source, carets) = snippet_of(&report, None);

    assert!(source.starts_with("query :: (xxx"), "{source}");
    assert_eq!(carets.find('^'), Some(9), "{carets}");
}

#[test]
fn a_long_line_of_a_fix_preview_is_cut_with_the_change_in_sight() {
    for at in [2, 150, 295] {
        let line = long_line(at, "NAME");
        let mut report = error_on(&line, "NAME");

        report.help.push(Help {
            message: "rename it".into(),
            fix: Some(Fix {
                text: &line,
                edits: vec![(at, at + 4, "OTHER".into())],
                lines: None,
            }),
        });

        // A terminal's width holds the whole row; without one, the code alone is held to what a source
        // line is, past the five columns of the gutter.
        let plain = Style::PLAIN;

        for (style, width, budget) in [
            (ASCII_STYLE, None, 125),
            (UNICODE_STYLE, Some(60), 60),
            (ASCII_STYLE, Some(40), 40),
            (plain, None, 205),
        ] {
            let mut report = report.clone();

            report.compact = false;
            let text = with_width(width, || report.render_with(style));
            let preview = text.lines().find(|l| l.contains(" ~ ")).unwrap();

            assert!(preview.contains("OTHER"), "{text}");
            assert!(preview.chars().count() <= budget, "{text}");
        }
    }

    // A removed line and the ones added in its place show the change too.
    let line = long_line(250, "NAME");
    let mut report = error_on(&line, "NAME");

    report.help.push(Help {
        message: "split it".into(),
        fix: Some(Fix {
            text: &line,
            edits: vec![(250, 254, "OTHER;\nmore".into())],
            lines: None,
        }),
    });
    let text = with_width(None, || report.render_with(ASCII_STYLE));
    let shown: Vec<&str> = text
        .lines()
        .filter(|l| l.contains(" - ") || l.contains(" + "))
        .collect();

    assert_eq!(shown.len(), 3, "{text}");
    assert!(shown.iter().all(|l| l.chars().count() <= 125), "{text}");
    assert!(shown[0].contains("NAME"), "{text}");
    assert!(shown[1].contains("OTHER;"), "{text}");
}

#[test]
fn carets_sit_under_what_follows_wide_characters() {
    // Two wide characters, and an `e` with a combining accent, before the marked name.
    let text = "s := \"\u{65e5}\u{672c}e\u{301}\"; y := nope;\n";
    let report = Report {
        primary: Some(label(text, "nope", None)),
        help: Vec::new(),
        notes: Vec::new(),
        ..unknown_name()
    };

    for style in [Style::PLAIN, ASCII_STYLE, UNICODE_STYLE] {
        let shown = report.render_with(style);
        let lines: Vec<&str> = shown.lines().collect();
        let marked = lines
            .iter()
            .position(|line| line.contains("nope;"))
            .expect("the source line");
        // The mark is the first character that is not part of the gutter or its padding.
        let under = lines[marked + 1];
        let caret = under
            .find(['^', '━', '─'])
            .expect("a line of marks under the source");
        let name = lines[marked].find("nope").expect("the name");

        // Columns before the name: one a character, two a wide one, none a combining one.
        assert_eq!(
            width_of(&lines[marked][..name]),
            width_of(&lines[marked + 1][..caret]),
            "{shown}"
        );
    }
}

fn width_of(text: &str) -> usize {
    super::width::text(text)
}

#[test]
fn widths_follow_the_unicode_tables() {
    // Pictographs shown as emoji, inside and outside the Basic Multilingual Plane.
    for wide in "\u{1f680}\u{1f7e2}\u{1fa70}\u{2705}\u{26a1}\u{2b50}\u{274c}\u{65e5}".chars() {
        assert_eq!(super::width::of(wide), 2, "U+{:04X}", u32::from(wide));
    }

    // A narrow symbol between wide ones, a text-style heart, and a letter.
    for narrow in "\u{303f}\u{2764}a\u{e9}".chars() {
        assert_eq!(super::width::of(narrow), 1, "U+{:04X}", u32::from(narrow));
    }

    // Combining marks outside the Latin ranges, and a zero-width joiner.
    for none in "\u{301}\u{5b0}\u{64e}\u{94d}\u{200d}\u{fe0f}".chars() {
        assert_eq!(super::width::of(none), 0, "U+{:04X}", u32::from(none));
    }
}
