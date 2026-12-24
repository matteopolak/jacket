//! Syntax colours for code on the site. Jai: keywords, types, strings, numbers, comments and
//! `#directives`, and names by what they are. What the type checker found (`semantic.rs`) or a
//! link's target decides a name's class; without either, the text around it does: what follows
//! it, and whether a struct, union or enum body declares it.
use jaic::highlight::{self, Kind};

use crate::markup::escape;

fn ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn span(out: &mut String, class: &str, text: &str) {
    out.push_str("<span class=\"");
    out.push_str(class);
    out.push_str("\">");
    out.push_str(&escape(text));
    out.push_str("</span>");
}

/// A written name that leads to a page: how much of its start is the link, where it goes, and the
/// class of what it names when the caller knows it.
type Link = (usize, String, Option<&'static str>);

/// Where a name leads and the class of what it names, when the caller knows it.
type Target = (String, Option<&'static str>);

/// `code` as HTML. `link` gives the page of a procedure the example calls, so a call to
/// `trim(...)` can lead to it. With `known`, what the type checker knows of the code: each name
/// it resolved takes the class of what it names (others keep the highlighter's own), and each
/// inlay hint is an empty `<span class="ih" data-ih="...">` whose text the page draws, so the
/// code's own text (what Copy and the editor take) is unchanged.
pub fn jai(code: &str, link: &dyn Fn(&str) -> Option<String>, known: Option<&Semantic>) -> String {
    tokens(
        code,
        &|w| link(w).map(|h| (w.len(), h, None)),
        Names::Called,
        known,
    )
}

/// A short expression as HTML, such as a default value: `link` is asked about every name, not
/// only the called ones, and answers its page and the class of what it names.
pub fn expr(code: &str, link: &dyn Fn(&str) -> Option<Target>) -> String {
    tokens(
        code,
        &|w| link(w).map(|(h, class)| (w.len(), h, class)),
        Names::Every,
        None,
    )
}

/// A declaration as written: `link` is asked about each written path (`Hash.Table`) that is not
/// being declared, and answers how much of its start (`Hash.Table`, or only `Hash`) leads to a
/// page, where, and the class of what it names.
pub fn declaration(code: &str, link: &dyn Fn(&str) -> Option<Link>) -> String {
    tokens(code, link, Names::Paths, None)
}

/// Highlighted HTML cut into one `<span class="ln">` per line, so a page can show some lines of a
/// program and hide the rest: lines outside `shown` (from zero) are `hidden`. Elements open at a
/// line's end (a comment over several lines) are closed there and opened again on the next line.
/// Each line but the last ends with its line break.
pub fn line_spans(html: &str, shown: std::ops::Range<usize>) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 4);
    let mut open: Vec<&str> = Vec::new();
    let mut line = 0;
    let start = |out: &mut String, line: usize, open: &[&str]| {
        out.push_str(if shown.contains(&line) {
            "<span class=\"ln\">"
        } else {
            "<span class=\"ln\" hidden>"
        });

        for tag in open {
            out.push_str(tag);
        }
    };
    let mut rest = html;

    start(&mut out, line, &open);

    while let Some(at) = rest.find(['<', '\n']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];

        if rest.starts_with('\n') {
            for tag in open.iter().rev() {
                out.push_str(if tag.starts_with("<a") {
                    "</a>"
                } else {
                    "</span>"
                });
            }

            out.push_str("\n</span>");
            line += 1;
            start(&mut out, line, &open);
            rest = &rest[1..];

            continue;
        }

        let end = rest.find('>').map_or(rest.len(), |e| e + 1);
        let tag = &rest[..end];

        if tag.starts_with("</") {
            open.pop();
        } else if !tag.ends_with("/>") {
            open.push(tag);
        }

        out.push_str(tag);
        rest = &rest[end..];
    }

    out.push_str(rest);
    out.push_str("</span>");
    out
}

/// What the type checker knows of a piece of code: names and inlay hints, by byte offset.
pub struct Semantic {
    roles: jaic::fxhash::HashMap<usize, String>,
    /// In order of offset.
    hints: Vec<(usize, String)>,
}

impl Semantic {
    /// The server's names (`line, character, class`) and hints (`line, character, text`) about a
    /// program whose line `first` (from zero) is the first line of `code`. Positions outside
    /// `code` are left out; characters are counted as the server counts them in this code, one
    /// per character.
    pub fn new(
        code: &str,
        first: u32,
        roles: &[(u32, u32, &str)],
        hints: &[(u32, u32, &str)],
    ) -> Semantic {
        let lines: Vec<(usize, &str)> = code
            .split('\n')
            .scan(0, |start, line| {
                let at = *start;

                *start += line.len() + 1;
                Some((at, line))
            })
            .collect();
        let offset = |line: u32, character: u32| -> Option<usize> {
            let (start, text) = lines.get(usize::try_from(line.checked_sub(first)?).ok()?)?;
            let within = text
                .char_indices()
                .nth(usize::try_from(character).ok()?)
                .map_or(text.len(), |(b, _)| b);

            Some(start + within)
        };
        let mut hints: Vec<(usize, String)> = hints
            .iter()
            .filter_map(|&(l, c, text)| Some((offset(l, c)?, text.to_owned())))
            .collect();

        hints.sort_by_key(|(at, _)| *at);
        Semantic {
            roles: roles
                .iter()
                .filter_map(|&(l, c, class)| Some((offset(l, c)?, class.to_owned())))
                .collect(),
            hints,
        }
    }
}

/// Which names `tokens` offers to its resolver.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Names {
    /// Those a call is made to.
    Called,
    /// All of them.
    Every,
    /// All of them as paths, except the ones the code declares.
    Paths,
}

fn tokens(
    code: &str,
    link: &dyn Fn(&str) -> Option<Link>,
    names: Names,
    known: Option<&Semantic>,
) -> String {
    let chars: Vec<(usize, char)> = code.char_indices().collect();
    // For each open brace, the class of the names declared directly in it: `p` in the body of a
    // struct or union, `e` in an enum's, none in code. `body` is the class the next brace opens
    // with, from the keyword before it.
    let mut bodies: Vec<Option<&'static str>> = Vec::new();
    let mut body: Option<&'static str> = None;
    // The next brace opens an `#if` or `else` block, which declares what the brace around it does.
    let mut conditional = false;
    let mut parens = 0usize;
    let mut out = String::with_capacity(code.len() * 2);
    let mut i = 0;
    let at = |n: usize| chars.get(n).map_or(code.len(), |&(b, _)| b);
    let hints = known.map_or(&[][..], |k| &k.hints[..]);
    let mut hinted = 0;
    // A hint goes before the first token that starts at or after its place.
    let mut hints_to = |out: &mut String, upto: usize| {
        while let Some((_, text)) = hints.get(hinted).filter(|(place, _)| *place <= upto) {
            out.push_str("<span class=\"ih\" data-ih=\"");
            out.push_str(&escape(text));
            out.push_str("\"></span>");
            hinted += 1;
        }
    };

    while i < chars.len() {
        let (start, _) = chars[i];

        hints_to(&mut out, start);

        let (end, kind) = highlight::token(code, start);
        let class = match kind {
            Kind::Comment => Some("c"),
            Kind::Str => Some("s"),
            Kind::Directive => Some("d"),
            Kind::Note => Some("a"),
            Kind::Number => Some("n"),
            Kind::Keyword => Some("k"),
            Kind::Type => Some("t"),
            Kind::Word | Kind::Other => None,
        };

        if let Some(class) = class {
            if kind == Kind::Keyword {
                match &code[start..end] {
                    "struct" | "union" => body = Some("p"),
                    "enum" | "enum_flags" => body = Some("e"),
                    "else" => conditional = true,
                    _ => {}
                }
            } else if kind == Kind::Directive {
                let text = &code[start..end];

                conditional |= text.starts_with("#if") || text.starts_with("#else");
            }

            span(&mut out, class, &code[start..end]);
            i = chars.partition_point(|&(b, _)| b < end);
        } else if kind == Kind::Word {
            let mut j = chars.partition_point(|&(b, _)| b < end);

            // The rest of a written path: `Hash.Table`.
            while names == Names::Paths
                && chars.get(j).is_some_and(|&(_, d)| d == '.')
                && chars.get(j + 1).is_some_and(|&(_, d)| ident_start(d))
            {
                j += 1;

                while j < chars.len() && ident_char(chars[j].1) {
                    j += 1;
                }
            }

            let path = &code[start..at(j)];
            let declared = code[at(j)..]
                .trim_start_matches([' ', '\t'])
                .starts_with(':');
            let wanted = match names {
                Names::Called => chars.get(j).is_some_and(|&(_, d)| d == '('),
                Names::Every => true,
                Names::Paths => !declared,
            };

            let name = path.rsplit('.').next().unwrap_or(path);
            let after = code[at(j)..].trim_start_matches([' ', '\t']);
            let member = bodies
                .last()
                .copied()
                .flatten()
                .filter(|_| parens == 0)
                .filter(|&class| {
                    // An enum member without a value is a name alone in its statement.
                    let alone = || {
                        code[..start].trim_end().ends_with(['{', ';'])
                            && after.starts_with([';', '}'])
                    };

                    declared || (class == "e" && alone())
                });
            let found = wanted.then(|| link(path)).flatten();
            let role = known
                .and_then(|k| k.roles.get(&start))
                .map(String::as_str)
                .or(found.as_ref().and_then(|f| f.2))
                .or(member)
                .or_else(|| role(&code[at(j)..], name));

            match found {
                Some((len, href, _)) if len <= path.len() && path.is_char_boundary(len) => {
                    let class = role.map_or_default(|r| format!(" class=\"{r}\""));

                    out.push_str(&format!(
                        "<a href=\"{}\"{class}>{}</a>{}",
                        escape(&href),
                        escape(&path[..len]),
                        escape(&path[len..])
                    ));
                }
                _ => match role {
                    Some(role) => span(&mut out, role, path),
                    None => out.push_str(&escape(path)),
                },
            }

            i = j;
        } else {
            match chars[i].1 {
                // The brace of an `#if` or `else` in a struct declares what the brace around it
                // does; any other brace with no keyword before it (a procedure's body) declares
                // no fields.
                '{' => {
                    let outer = bodies.last().copied().flatten();
                    let inner = body.take().or(outer.filter(|_| conditional));

                    conditional = false;
                    bodies.push(inner);
                }
                '}' => {
                    bodies.pop();
                }
                ';' => {
                    body = None;
                    conditional = false;
                }
                '(' => parens += 1,
                ')' => parens = parens.saturating_sub(1),
                _ => {}
            }

            out.push_str(&escape(&code[start..at(i + 1)]));
            i += 1;
        }
    }

    hints_to(&mut out, code.len());

    out
}

/// Whether `rest` starts with an assignment: `=` or an operator with `=` (`+=`, `<<=`), not `==`.
fn assigns(rest: &str) -> bool {
    const OPERATORS: [&str; 10] = ["+=", "-=", "*=", "/=", "%=", "|=", "&=", "^=", "<<=", ">>="];

    (rest.starts_with('=') && !rest.starts_with("==") && !rest.starts_with("=>"))
        || OPERATORS.iter().any(|op| rest.starts_with(op))
}

/// What follows the rest of a name list when it ends in a declaration or an assignment:
/// `a, b, c := f()` gives `:= f()` from `, b, c := f()`, and `a, b = b, a` gives `= b, a`, so every
/// name in the list is a variable. None when the list is followed by neither.
fn after_name_list(mut rest: &str) -> Option<&str> {
    if !rest.starts_with(',') {
        return None;
    }

    while let Some(next) = rest.strip_prefix(',') {
        let next = next.trim_start();
        let len = next.find(|c: char| !ident_char(c)).unwrap_or(next.len());

        if !next.starts_with(ident_start) {
            return None;
        }

        rest = next[len..].trim_start();
    }

    (rest.starts_with(':') || assigns(rest)).then_some(rest)
}

/// The class of `name` from what follows it: `f` for a procedure it declares or calls, `t` for a
/// struct, enum or union it declares or a polymorphic type it instantiates (`Box(T)`: types are
/// capitalized, procedures are not), `v` for any other name it declares (a variable, a parameter,
/// a field or a constant) or assigns to, and none for a plain use.
fn role(after: &str, name: &str) -> Option<&'static str> {
    let rest = after.trim_start_matches([' ', '\t']);
    let rest = after_name_list(rest).unwrap_or(rest);

    if after.starts_with('(') {
        return Some(if name.starts_with(|c: char| c.is_ascii_uppercase()) {
            "t"
        } else {
            "f"
        });
    }

    let Some(value) = rest.strip_prefix("::") else {
        return (rest.starts_with(':') || assigns(rest)).then_some("v");
    };
    let value = value.trim_start_matches([' ', '\t']);
    let word = value.split(|c: char| !ident_char(c)).next().unwrap_or("");

    Some(match word {
        "struct" | "enum" | "enum_flags" | "union" => "t",
        "inline" | "no_inline" => "f",
        _ if value.starts_with('(') => "f",
        _ => "v",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declarations_link_written_paths_but_not_what_they_declare() {
        let html = declaration(
            "Box :: struct(T: Type) {\n    next: *Box(T);\n    table: Hash.Table(int, T);\n    tag: Hash.Kind.ONE;\n}",
            &|path| match path {
                "Box" => Some((3, "/Box/".into(), Some("t"))),
                "Hash.Table" => Some((10, "/Table/".into(), Some("t"))),
                "Hash.Kind.ONE" => Some((9, "/Kind/".into(), Some("t"))),
                _ => None,
            },
        );

        // `Box ::` declares, `*Box(T)` names.
        assert!(!html.contains("Box</a> ::"), "{html}");
        assert!(
            html.contains("*<a href=\"/Box/\" class=\"t\">Box</a>(T)"),
            "{html}"
        );
        assert!(
            html.contains("<a href=\"/Table/\" class=\"t\">Hash.Table</a>("),
            "{html}"
        );
        assert!(
            html.contains("<a href=\"/Kind/\" class=\"t\">Hash.Kind</a>.ONE"),
            "{html}"
        );
        // The field named like a type is not linked either; it is a field.
        assert!(html.contains("<span class=\"p\">table</span>: "), "{html}");
        assert!(html.contains("<span class=\"k\">struct</span>"), "{html}");
        // A parameter of the struct is not a field.
        assert!(html.contains("(<span class=\"v\">T</span>: "), "{html}");
    }

    #[test]
    fn a_declaration_colours_names_by_what_they_link_to_and_its_members() {
        let html = declaration(
            "Shade :: enum u8 {\n    DARK;\n    LIGHT :: MAX_SHADE;\n}",
            &|path| (path == "MAX_SHADE").then(|| (9, "/MAX/".into(), Some("v"))),
        );

        assert!(html.contains("<span class=\"e\">DARK</span>;"), "{html}");
        assert!(
            html.contains("<span class=\"e\">LIGHT</span> :: "),
            "{html}"
        );
        assert!(
            html.contains("<a href=\"/MAX/\" class=\"v\">MAX_SHADE</a>;"),
            "{html}"
        );
        let html = declaration(
            "Job :: struct {\n    run: (data: *void) -> Status;\n}",
            &|path| (path == "Status").then(|| (6, "/Status/".into(), Some("t"))),
        );

        assert!(html.contains("<span class=\"p\">run</span>: "), "{html}");
        assert!(html.contains("(<span class=\"v\">data</span>: "), "{html}");
        assert!(
            html.contains("<a href=\"/Status/\" class=\"t\">Status</a>;"),
            "{html}"
        );
    }

    #[test]
    fn a_procedure_body_in_a_struct_declares_no_fields() {
        let html = declaration(
            "S :: struct {\n    a: int;\n    go :: (n: int) {\n        k: int = 1;\n    }\n    #if A {\n        b: int;\n    } else {\n        c: int;\n    }\n}",
            &|_| None,
        );

        assert!(html.contains("<span class=\"p\">a</span>: "), "{html}");
        assert!(!html.contains("<span class=\"p\">k</span>"), "{html}");
        assert!(html.contains("<span class=\"p\">b</span>: "), "{html}");
        assert!(html.contains("<span class=\"p\">c</span>: "), "{html}");
    }

    #[test]
    fn checked_names_win_over_the_guess_from_the_text() {
        // `Vec(2)` reads like a type instantiated, `x` like a plain use; the checker knows
        // better.
        let code = "v := Vec(2);\nprint(v.x);";
        let known = Semantic::new(code, 0, &[(0, 5, "f"), (1, 8, "p"), (1, 6, "v")], &[]);
        let html = jai(code, &|_| None, Some(&known));

        assert!(html.contains("<span class=\"f\">Vec</span>("), "{html}");
        assert!(
            html.contains("<span class=\"v\">v</span>.<span class=\"p\">x</span>"),
            "{html}"
        );
    }

    #[test]
    fn tokens_get_classes_and_calls_link() {
        let html = jai(
            "found := trim(\"a<b\"); // note\nx: int = 0x1F; #char \"=\";",
            &|name| (name == "trim").then(|| "/trim.html".into()),
            None,
        );

        assert!(html.contains("<a href=\"/trim.html\" class=\"f\">trim</a>("));
        assert!(html.contains("<span class=\"s\">&quot;a&lt;b&quot;</span>"));
        assert!(html.contains("<span class=\"c\">// note</span>"));
        assert!(html.contains("<span class=\"t\">int</span>"));
        assert!(html.contains("<span class=\"n\">0x1F</span>"));
        assert!(html.contains("<span class=\"d\">#char</span>"));
    }

    #[test]
    fn procedures_declared_names_and_notes_get_classes() {
        let html = jai(
            "Point :: struct { x: int; }\nmove :: (p: *Point) { p.x = clamp(p.x); }\nLIMIT :: 10;\nsetup :: () #foreign lib; @Allocates",
            &|_| None,
            None,
        );

        assert!(
            html.contains("<span class=\"t\">Point</span> :: "),
            "{html}"
        );
        // A field is not a variable.
        assert!(html.contains("<span class=\"p\">x</span>: "), "{html}");
        assert!(
            html.contains("<span class=\"f\">move</span> :: ("),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"v\">p</span>: *Point"),
            "{html}"
        );
        assert!(html.contains("<span class=\"f\">clamp</span>("), "{html}");
        assert!(
            html.contains("<span class=\"v\">LIMIT</span> :: "),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"a\">@Allocates</span>"),
            "{html}"
        );
        // A plain use keeps no class.
        assert!(html.contains("(p.x)"), "{html}");
    }

    #[test]
    fn every_name_in_a_list_of_declarations_is_a_variable() {
        for code in [
            "a, b, c := f();",
            "a,b,c:=f();",
            "a, b,\n    c := f();",
            "a, b, c : int = f();",
            "a, b, c :: f();",
        ] {
            let html = jai(code, &|_| None, None);

            for name in ["a", "b", "c"] {
                assert!(
                    html.contains(&format!("<span class=\"v\">{name}</span>")),
                    "{code}: {html}"
                );
            }
        }
    }

    #[test]
    fn the_names_an_assignment_writes_to_are_variables() {
        for (code, names) in [
            (
                "kind, _, next = next_token(source, next);",
                &["kind", "_", "next"][..],
            ),
            ("a,b = b,a;", &["a", "b"]),
            ("total = 0;", &["total"]),
            ("total += x;", &["total"]),
            ("bits <<= 1;", &["bits"]),
        ] {
            let html = jai(code, &|_| None, None);

            for name in names {
                assert!(
                    html.contains(&format!("<span class=\"v\">{name}</span>")),
                    "{code}: {html}"
                );
            }
        }

        // A comparison writes nothing, and neither do the values read on the right.
        for code in ["a == b;", "if a, b == c {}", "x = y;"] {
            let html = jai(code, &|_| None, None);

            assert!(
                !html.contains("<span class=\"v\">a</span>"),
                "{code}: {html}"
            );
            assert!(
                !html.contains("<span class=\"v\">y</span>"),
                "{code}: {html}"
            );
        }
    }

    #[test]
    fn an_editor_takes_names_from_the_server_and_shows_its_hints() {
        let code = "main :: () {\n    total := add(width, 2);\n    p.x = total;\n}";
        let known = Semantic::new(
            code,
            0,
            &[(1, 4, "v"), (1, 13, "f"), (1, 17, "v"), (2, 10, "v")],
            &[(1, 9, ": int"), (1, 17, "a: ")],
        );
        let html = jai(code, &|_| None, Some(&known));

        // A name the server knows takes its class; one it does not keeps the highlighter's own.
        assert!(html.contains("<span class=\"v\">width</span>"), "{html}");
        assert!(html.contains("<span class=\"f\">main</span>"), "{html}");
        assert!(
            html.contains("p.<span class=\"v\">x</span> = <span class=\"v\">total</span>;"),
            "{html}"
        );
        // Hints sit where the server put them and carry their text outside the code's own.
        assert!(
            html.contains(
                "<span class=\"v\">total</span><span class=\"ih\" data-ih=\": int\"></span> :="
            ),
            "{html}"
        );
        assert!(
            html.contains(
                "(<span class=\"ih\" data-ih=\"a: \"></span><span class=\"v\">width</span>"
            ),
            "{html}"
        );
        // The hints add no text of their own, so the code reads (and copies) as written.
        let text = regex_lite::Regex::new("<[^>]*>")
            .unwrap()
            .replace_all(&html, "");

        assert_eq!(text, escape(code));
    }

    #[test]
    fn an_editor_showing_part_of_a_program_shifts_the_servers_lines() {
        let code = "    x := y;";
        // The program's line 7 is the first line shown.
        let known = Semantic::new(code, 7, &[(7, 9, "v"), (2, 0, "f")], &[(7, 5, ": int")]);
        let html = jai(code, &|_| None, Some(&known));

        assert!(html.contains("<span class=\"v\">y</span>"), "{html}");
        assert!(
            html.contains("x</span><span class=\"ih\" data-ih=\": int\"></span> :="),
            "{html}"
        );
    }

    #[test]
    fn a_program_split_into_lines_hides_those_outside_the_part_shown() {
        let html = jai("a := 1; /* one\ntwo */\nb := 2;\nc := 3;", &|_| None, None);
        let lines = line_spans(&html, 1..3);

        // A comment over two lines is closed at the line end and opened again on the next.
        assert!(
            lines.starts_with("<span class=\"ln\" hidden><span class=\"v\">a</span> := <span class=\"n\">1</span>; <span class=\"c\">/* one</span>\n</span>"),
            "{lines}"
        );
        assert!(
            lines.contains("<span class=\"ln\"><span class=\"c\">two */</span>\n</span><span class=\"ln\"><span class=\"v\">b</span>"),
            "{lines}"
        );
        // The last line has no line break after it.
        assert!(lines.ends_with("<span class=\"ln\" hidden><span class=\"v\">c</span> := <span class=\"n\">3</span>;</span>"), "{lines}");
    }

    #[test]
    fn a_block_comment_is_one_comment_even_when_nested() {
        let html = jai("a /* int /* inner */ struct */ b", &|_| None, None);

        assert!(
            html.contains("<span class=\"c\">/* int /* inner */ struct */</span>"),
            "{html}"
        );
        assert!(!html.contains("<span class=\"t\">int</span>"), "{html}");
    }
}

/// `code` as HTML when `lang` is a shell or TOML; `None` for other languages, which stay plain.
pub fn other(lang: &str, code: &str) -> Option<String> {
    match lang {
        "sh" | "bash" | "shell" | "zsh" | "console" | "powershell" | "ps1" | "pwsh" => {
            Some(code.lines().map(shell_line).collect::<Vec<_>>().join("\n"))
        }
        "toml" => Some(code.lines().map(toml_line).collect::<Vec<_>>().join("\n")),
        _ => None,
    }
}

/// The end of a quoted string starting at `start` (the quote), past the closing quote.
fn quoted(chars: &[char], start: usize) -> usize {
    let quote = chars[start];
    let mut i = start + 1;

    while i < chars.len() && chars[i] != quote {
        if chars[i] == '\\' && quote == '"' {
            i += 1;
        }

        i += 1;
    }

    (i + 1).min(chars.len())
}

/// One line of a shell session: the command name of each pipeline step, flags, variables, strings
/// and comments. A leading `$ ` prompt is kept as written.
fn shell_line(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let text = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
    let mut out = String::new();
    let mut i = 0;
    let mut command = true;

    while i < chars.len() {
        let c = chars[i];
        let at_word = i == 0 || chars[i - 1].is_whitespace();

        if c == '#' && at_word {
            span(&mut out, "c", &text(i, chars.len()));
            break;
        }

        if c == '"' || c == '\'' {
            let end = quoted(&chars, i);

            span(&mut out, "s", &text(i, end));
            i = end;
            command = false;

            continue;
        }

        if c == '$'
            && chars
                .get(i + 1)
                .is_some_and(|n| ident_start(*n) || *n == '{')
        {
            let mut end = i + 1;

            while end < chars.len() && (ident_char(chars[end]) || matches!(chars[end], '{' | '}')) {
                end += 1;
            }

            span(&mut out, "n", &text(i, end));
            // `FOO=$HOME cmd`: the value of an assignment comes before the command.
            command = command && i > 0 && chars[i - 1] == '=';
            i = end;

            continue;
        }

        if c == '|' || c == ';' || c == '&' {
            out.push_str(&escape(&c.to_string()));
            command = true;
            i += 1;

            continue;
        }

        if c.is_whitespace() {
            out.push(c);
            i += 1;

            continue;
        }

        // The first character is this word's whatever it is, such as the `$` of `$(date)`.
        let mut end = i + 1;

        while end < chars.len()
            && !chars[end].is_whitespace()
            && !matches!(chars[end], '|' | ';' | '"' | '\'' | '$')
        {
            end += 1;
        }

        let word = text(i, end);

        if command && word == "$" {
            out.push_str(&escape(&word));
        } else if command && !word.contains('=') {
            span(&mut out, "k", &word);
            command = false;
        } else if word.starts_with('-') && at_word {
            span(&mut out, "d", &word);
        } else {
            out.push_str(&escape(&word));
        }

        i = end;
    }

    out
}

/// One line of TOML: table headers, keys, strings, numbers, booleans and comments.
fn toml_line(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let text = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
    let mut out = String::new();
    let trimmed = line.trim_start();
    let lead = chars.len() - trimmed.chars().count();

    out.push_str(&text(0, lead));
    let mut i = lead;

    if trimmed.starts_with('[') {
        let end = chars[i..]
            .iter()
            .position(|&c| c == ']')
            .map_or(chars.len(), |p| {
                let mut e = i + p + 1;

                if chars.get(e) == Some(&']') {
                    e += 1;
                }

                e
            });

        span(&mut out, "t", &text(i, end));
        i = end;
    } else if let Some(eq) = chars[i..].iter().position(|&c| c == '=') {
        let key = text(i, i + eq);
        let name = key.trim_end();

        if !name.is_empty() && !name.starts_with('#') {
            span(&mut out, "d", name);
            out.push_str(&key[name.len()..]);
            i += eq;
        }
    }

    while i < chars.len() {
        let c = chars[i];

        if c == '#' {
            span(&mut out, "c", &text(i, chars.len()));
            break;
        }

        if c == '"' || c == '\'' {
            let end = quoted(&chars, i);

            span(&mut out, "s", &text(i, end));
            i = end;

            continue;
        }

        if c.is_ascii_digit()
            || ((c == '-' || c == '+') && chars.get(i + 1).is_some_and(char::is_ascii_digit))
        {
            let mut end = i + 1;

            while end < chars.len()
                && (chars[end].is_ascii_alphanumeric()
                    || matches!(chars[end], '.' | '_' | ':' | '-'))
            {
                end += 1;
            }

            span(&mut out, "n", &text(i, end));
            i = end;

            continue;
        }

        if ident_start(c) {
            let mut end = i;

            while end < chars.len() && ident_char(chars[end]) {
                end += 1;
            }

            let word = text(i, end);

            if word == "true" || word == "false" {
                span(&mut out, "k", &word);
            } else {
                out.push_str(&escape(&word));
            }

            i = end;

            continue;
        }

        out.push_str(&escape(&c.to_string()));
        i += 1;
    }

    out
}

#[cfg(test)]
mod other_tests {
    use super::other;

    #[test]
    fn shell_keeps_a_dollar_that_names_no_variable() {
        let html = other("sh", "$ echo $(date) $? $1 $").unwrap();

        assert!(html.starts_with("$ "), "{html}");
        assert!(html.contains("$(date)") && html.contains("$?"), "{html}");
    }

    #[test]
    fn shell_marks_commands_flags_strings_and_comments() {
        let html = other(
            "sh",
            "jacket test --exact 'a b' | head # first\nFOO=$HOME ls",
        )
        .unwrap();

        assert!(html.contains("<span class=\"k\">jacket</span>"));
        assert!(html.contains("<span class=\"d\">--exact</span>"));
        assert!(
            html.contains("<span class=\"s\">&#39;a b&#39;</span>")
                || html.contains("<span class=\"s\">'a b'</span>")
        );
        assert!(html.contains("<span class=\"k\">head</span>"));
        assert!(html.contains("<span class=\"c\"># first</span>"));
        assert!(html.contains("<span class=\"n\">$HOME</span>"));
        assert!(html.contains("<span class=\"k\">ls</span>"));
    }

    #[test]
    fn toml_marks_tables_keys_and_values() {
        let html = other(
            "toml",
            "[[doc.page]]\nname = \"Guide\" # shown\nwidth = 2\nok = true",
        )
        .unwrap();

        assert!(html.contains("<span class=\"t\">[[doc.page]]</span>"));
        assert!(html.contains("<span class=\"d\">name</span> = <span class=\"s\">"));
        assert!(html.contains("<span class=\"c\"># shown</span>"));
        assert!(html.contains("<span class=\"n\">2</span>"));
        assert!(html.contains("<span class=\"k\">true</span>"));
        assert!(other("text", "x").is_none());
    }
}

/// A finding as the terminal shows it, in colour: the `error[rule]` header, the `-->` or `╭─[`
/// place, the gutter, the `^^^` markers with their labels, and the `help:`/`note:` lines.
///
/// Classes: `de`/`dw` (error and warning, for the header and its markers), `dm` (the muted
/// frame), `dk` (secondary `---` markers), `dh` (`help:` and `note:` labels), `dc` (a fix line's
/// `~`), `da` (`+`), `dd` (`-`).
pub fn diagnostic(text: &str) -> String {
    let mut level = "de";
    let mut out = Vec::new();

    for line in text.lines() {
        let mut html = String::new();
        let trimmed = line.trim_start();
        let indent = &line[..line.len() - trimmed.len()];
        let (place, header) = located(trimmed);
        let kind = ["error", "warning"].into_iter().find(|k| {
            header
                .strip_prefix(k)
                .is_some_and(|r| r.starts_with(['[', ':']))
        });

        if let Some(kind) = kind {
            level = if kind == "error" {
                "de"
            } else {
                "dw"
            };
            let colon = header.find(':').unwrap_or(header.len());

            html.push_str(&escape(indent));

            if !place.is_empty() {
                span(&mut html, "dm", place);
            }

            span(&mut html, level, &header[..colon]);
            html.push_str(&escape(&header[colon..]));
        } else if let Some(place) = trimmed.strip_prefix("--> ") {
            html.push_str(&escape(indent));
            span(&mut html, "dm", "-->");
            html.push(' ');
            html.push_str(&escape(place));
        } else if let Some(place) = trimmed
            .strip_prefix("╭─[")
            .and_then(|p| p.strip_suffix(']'))
        {
            html.push_str(&escape(indent));
            span(&mut html, "dm", "╭─[");
            html.push_str(&escape(place));
            span(&mut html, "dm", "]");
        } else if trimmed == "╰─" {
            html.push_str(&escape(indent));
            span(&mut html, "dm", trimmed);
        } else if let Some((label, rest)) = ["= note:", "= help:", "help:", "note:"]
            .into_iter()
            .find_map(|l| header.strip_prefix(l).map(|r| (l, r)))
        {
            html.push_str(&escape(indent));

            if !place.is_empty() {
                span(&mut html, "dm", place);
            }

            span(&mut html, "dh", label);
            html.push_str(&escape(rest));
        } else {
            gutter_line(&mut html, line, level);
        }

        out.push(html);
    }

    out.join("\n")
}

/// Splits a compiler message's `file:line:col: ` place from the `error[...]` that follows it.
/// A line without one comes back whole, with an empty place.
fn located(line: &str) -> (&str, &str) {
    let Some(at) = line.find(": ") else {
        return ("", line);
    };
    let place = &line[..at];
    let numbered = place
        .rsplit(':')
        .next()
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));

    if numbered && !place.contains(' ') {
        line.split_at(at + 2)
    } else {
        ("", line)
    }
}

/// A line of the snippet, in either layout: `  5 | code`, `    |   ^^^ label`, a fix line
/// `  5 ~ code`, or `  5 │ code`, `    · ━━━ label`, `    ┆`.
fn gutter_line(html: &mut String, line: &str, level: &str) {
    let body = line.trim_start();
    let number = body.len() - body.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let after = &body[number..];
    let bar = after.trim_start();
    let Some(sign) = bar
        .chars()
        .next()
        .filter(|c| matches!(c, '|' | '│' | '·' | '┆' | '~' | '+' | '-'))
    else {
        if number == 0 && body.starts_with('^') {
            // The marker line of a message without a gutter.
            let run = body.len() - body.trim_start_matches('^').len();

            html.push_str(&escape(&line[..line.len() - body.len()]));
            labelled(html, level, &body[..run], &body[run..]);

            return;
        }

        html.push_str(&escape(line));

        return;
    };
    let frame_end = line.len() - bar.len();

    html.push_str(&escape(&line[..frame_end]));
    let rest = &bar[sign.len_utf8()..];
    let class = match sign {
        '~' => "dc",
        '+' => "da",
        '-' => "dd",
        _ => "dm",
    };

    span(html, class, &sign.to_string());
    let marks = rest.trim_start();

    // Only a line without a number can be markers: `5 |     -x` is code.
    if number == 0
        && matches!(sign, '|' | '│' | '·')
        && let Some((lead, run, after)) = marker(marks)
    {
        html.push_str(&escape(&rest[..rest.len() - marks.len()]));

        if let Some(c) = lead.chars().next() {
            span(html, "dk", &c.to_string());
            html.push_str(&lead[c.len_utf8()..]);
        }

        let class = if run.starts_with(['^', '━']) {
            level
        } else {
            "dk"
        };

        labelled(html, class, run, after);
    } else if number > 0 {
        // A numbered line is source code (or a fix to it), maybe after a multi-line label's
        // `╭`/`│`.
        let mut chars = rest.chars();

        match (chars.next(), chars.next(), chars.next()) {
            (Some(' '), Some(c @ ('╭' | '│')), Some(' ')) => {
                html.push(' ');
                span(html, "dk", &c.to_string());
                html.push(' ');
                html.push_str(&tokens(chars.as_str(), &|_| None, Names::Called, None));
            }
            _ => html.push_str(&tokens(rest, &|_| None, Names::Called, None)),
        }
    } else {
        html.push_str(&escape(rest));
    }
}

/// Marks (`^^^`) and what follows them, `after`: the space before the label, then the label,
/// both in the class of the marks. The space is kept as written, so the text is unchanged.
fn labelled(html: &mut String, class: &str, run: &str, after: &str) {
    let label = after.trim_start();

    span(html, class, run);
    html.push_str(&escape(&after[..after.len() - label.len()]));

    if !label.is_empty() {
        span(html, class, label);
    }
}

/// Splits an annotation line's text into a multi-line label's connector (`│ `), the marks
/// (`^^^`, `---`, `━━━`, `───`, or a multi-line label's end `╰───` / `\___`) and what follows
/// them (the label, after its space).
fn marker(marks: &str) -> Option<(&str, &str, &str)> {
    let lead_len = match marks.chars().next() {
        Some(c @ ('│' | '|')) if marks[c.len_utf8()..].starts_with(' ') => {
            marks.len() - marks[c.len_utf8()..].trim_start_matches(' ').len()
        }
        _ => 0,
    };
    let (lead, body) = marks.split_at(lead_len);
    let first = body.chars().next()?;
    let run = match first {
        '^' | '━' => body.len() - body.trim_start_matches(['^', '━']).len(),
        '-' | '─' => body.len() - body.trim_start_matches(['-', '─']).len(),
        '╰' | '\\' => {
            let tail = &body[first.len_utf8()..];
            first.len_utf8() + tail.len() - tail.trim_start_matches(['─', '_']).len()
        }
        _ => return None,
    };

    Some((lead, &body[..run], &body[run..]))
}

#[cfg(test)]
mod diagnostic_tests {
    use super::diagnostic;

    #[test]
    fn colours_the_parts_of_a_finding() {
        let html = diagnostic(
            "warning[unused_variable]: `x` is never used\n  --> a.jai:2:5\n   |\n 2 |     x := 1;\n   |     ^ not read\n   |\nhelp: remove it\n 2 ~     \n   = note: `unused_variable` is `warn` by default",
        );

        assert!(html.starts_with("<span class=\"dw\">warning[unused_variable]</span>: "));
        assert!(html.contains("<span class=\"dm\">--&gt;</span> a.jai:2:5"));
        assert!(html.contains("<span class=\"dw\">^</span> <span class=\"dw\">not read</span>"));
        assert!(html.contains("<span class=\"dh\">help:</span> remove it"));
        assert!(html.contains("<span class=\"dc\">~</span>"));
        assert!(html.contains("<span class=\"dh\">= note:</span> `unused_variable`"));
        assert!(diagnostic(" 4 -     x = x;").contains("<span class=\"dd\">-</span>"));
        // Code that starts with `-` is not a marker.
        assert!(!diagnostic(" 2 |     -x").contains("dk"));
    }

    #[test]
    fn a_compiler_message_keeps_its_place_muted_before_the_coloured_header() {
        let html = diagnostic("main.jai:1:23: error[type-mismatch]: expected `s64`");

        assert!(html.starts_with(
            "<span class=\"dm\">main.jai:1:23: </span><span class=\"de\">error[type-mismatch]</span>: "
        ));
        // Prose that only happens to contain `: ` is left alone.
        assert_eq!(diagnostic("note: x"), "<span class=\"dh\">note:</span> x");
        assert!(!diagnostic("the rule: error[x]").contains("de"));
    }

    #[test]
    fn a_note_keeps_its_place_muted_and_its_label_coloured() {
        assert_eq!(
            diagnostic("main.jai:4:12: note: expected because of this type"),
            "<span class=\"dm\">main.jai:4:12: </span><span class=\"dh\">note:</span> expected because of this type"
        );
        assert_eq!(
            diagnostic("error: x\n   ^^^ here"),
            "<span class=\"de\">error</span>: x\n   <span class=\"de\">^^^</span> <span class=\"de\">here</span>"
        );
    }

    /// The same cases `site/assets/output.mjs` is checked against.
    #[test]
    fn matches_the_browser_colouring() {
        let cases: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("doc/site/tests/fixtures/output.json")).unwrap();

        assert!(!cases.is_empty());

        for case in cases {
            let text = case["text"].as_str().unwrap();

            assert_eq!(diagnostic(text), case["html"].as_str().unwrap(), "{text}");
        }
    }
}
