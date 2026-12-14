//! The migrations, oldest change first. Each is a `Migration` constant and an entry in
//! [`MIGRATIONS`]; `docs/tools/jacket-migrate.md` lists them for users.
use jaic::lexer::{P, Tok, Token};

use super::{Answer, CompileError, Detect, Migration, Source};

mod backticks;

/// Whether `word` occurs in `text` as a whole name, not inside a longer one.
fn has_word(text: &str, word: &str) -> bool {
    let name = |b: u8| b.is_ascii_alphanumeric() || b == b'_';

    text.match_indices(word).any(|(at, _)| {
        let before = text.as_bytes()[..at].last().copied();
        let after = text.as_bytes().get(at + word.len()).copied();

        !before.is_some_and(name) && !after.is_some_and(name)
    })
}

/// Whether `text` passes an argument named `name` (`f(x, name = value)`): the name follows a
/// `(` or a `,` and `=` follows it, but not `==`.
fn named_argument(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let rest = text[at + name.len()..].trim_start();
        let before = text[..at].trim_end().as_bytes().last().copied();

        has_word(&text[at..], name)
            && matches!(before, Some(b'(' | b','))
            && rest.starts_with('=')
            && !rest.starts_with("==")
    })
}

/// Whether some `ifx` has a `;` right before an `else` at its own bracket depth.
fn ifx_semicolon_before_else(text: &str) -> bool {
    text.match_indices("ifx").any(|(at, _)| {
        if !has_word(&text[at..], "ifx")
            || text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_')
        {
            return false;
        }

        let mut depth = 0usize;

        for (i, c) in text[at..].char_indices() {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => match depth.checked_sub(1) {
                    Some(d) => depth = d,
                    None => return false,
                },
                ';' if depth == 0 => {
                    let rest = text[at + i + 1..].trim_start();

                    return rest.starts_with("else")
                        && !rest[4..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
                }
                _ => {}
            }
        }

        false
    })
}

/// Every migration, in the order the language changed.
pub static MIGRATIONS: &[Migration] = &[
    FOREIGN_LIBRARY_DIRECTIVE,
    VECTOR_COMPONENT_CONSTRUCTOR,
    RENAMED_IDENTIFIERS,
    ALLOCATOR_CONTEXT_ARGUMENT,
    RENAMED_ARGUMENTS,
    VERSIONED_MODULE_IMPORT,
    REMOVED_MODULES,
    LONG_DOUBLE_MODULE,
    IFX_SEMICOLON_BEFORE_ELSE,
    TABLE_FIND_RESULT_ORDER,
    PLACE_DIRECTIVE,
    PREFIX_DEREFERENCE,
    DECODED_MARKER_FREE,
    backticks::BACKTICK_RETURN,
    backticks::BACKTICK_DEFER,
    backticks::BACKTICK_PUSH_CONTEXT,
    backticks::BACKTICK_NAME,
    backticks::BACKTICK_FOR_EXPANSION,
];

/// `#foreign_library` and `#foreign_system_library` became `#library` and `#system_library`.
const FOREIGN_LIBRARY_DIRECTIVE: Migration = Migration {
    name: "foreign-library-directive",
    summary: "`#foreign_library` and `#foreign_system_library` are `#library` and `#system_library`",
    ambiguous: false,
    detect: Detect::Tokens(foreign_library),
};

/// The old directive names mean exactly what the new ones do, so every occurrence is renamed.
fn foreign_library(source: &Source) -> Vec<Answer> {
    source
        .tokens
        .iter()
        .filter_map(|t| {
            let new = match t.tok.directive()? {
                "foreign_library" => "#library",
                "foreign_system_library" => "#system_library",
                _ => return None,
            };

            Some(Answer::Edit {
                start: t.span.start as usize,
                end: t.span.end as usize,
                text: new.into(),
            })
        })
        .collect()
}

/// `make_vector2(x, y)` and its siblings lost their one-argument-per-component overloads.
const VECTOR_COMPONENT_CONSTRUCTOR: Migration = Migration {
    name: "vector-component-constructor",
    summary: "`make_vector2(x, y)` (one argument per component) is the literal `Vector2.{x, y}`",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["argument-count", "call-no-overload-matches-arguments"],
        answer: vector_constructor,
        candidate: |text| {
            ["make_vector2", "make_vector3", "make_vector4"]
                .iter()
                .any(|n| has_word(text, n))
        },
    },
};

/// A call `make_vectorN` with exactly N arguments that no longer matches becomes the struct
/// literal of `VectorN`, whose members are the components in order. A qualifier stays:
/// `Math.make_vector3(a, b, c)` becomes `Math.Vector3.{a, b, c}`.
fn vector_constructor(e: &CompileError, source: &Source) -> Option<Answer> {
    let (call, ty, components) = calls_containing(source.tokens, e.start)
        .into_iter()
        .find_map(|call| {
            let Tok::Ident(name) = &source.tokens[call.callee].tok else {
                return None;
            };

            match name.as_str() {
                "make_vector2" => Some((call, "Vector2", 2)),
                "make_vector3" => Some((call, "Vector3", 3)),
                "make_vector4" => Some((call, "Vector4", 4)),
                _ => None,
            }
        })?;

    if call.arguments(source.tokens) != components {
        return None;
    }

    let open = &source.tokens[call.open];
    let close = &source.tokens[call.close];
    let inner = source.slice(open.span.end as usize, close.span.start as usize);

    Some(Answer::Edit {
        start: source.tokens[call.callee].span.start as usize,
        end: close.span.end as usize,
        text: format!("{ty}.{{{inner}}}"),
    })
}

/// Names that were renamed with the same meaning: the old name, then the new one. The standard
/// library keeps most old names as deprecated aliases, so a use is found by its deprecation
/// warning, or by `unknown-identifier` where the alias is gone. A bare `Swap` or `get_time` that
/// the program declares or imports itself is neither, and is left alone.
const RENAMED_IDENTIFIER_TABLE: &[(&str, &str)] = &[
    ("Swap", "swap"),
    ("get_time", "seconds_since_init"),
    // `bubble_sort(array, compare)` and `quick_sort(array, compare)` take the same arguments.
    // Equal elements may change places.
    ("bubble_sort", "quick_sort"),
    ("__temporary_allocator", "temp"),
    ("Build_Output_Type", "Build_Options.Output_Type"),
];

/// Procedures with no arguments that became an expression: the call `old()` is replaced.
const RENAMED_CALL_TABLE: &[(&str, &str)] = &[(
    "compiler_get_command_line_arguments",
    "get_build_options().compile_time_command_line",
)];

/// Procedures and types that were renamed (`Swap` is `swap`).
const RENAMED_IDENTIFIERS: Migration = Migration {
    name: "renamed-identifiers",
    summary: "`Swap`, `get_time`, `bubble_sort`, `__temporary_allocator` and a few more have new names",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["unknown-identifier", "deprecated-use"],
        answer: renamed_identifier,
        candidate: renamed_identifier_candidate,
    },
};

fn renamed_identifier_candidate(text: &str) -> bool {
    RENAMED_IDENTIFIER_TABLE
        .iter()
        .chain(RENAMED_CALL_TABLE)
        .any(|(old, _)| has_word(text, old))
}

/// A name from the tables gets its new name. The checker's diagnostic is the proof that the name
/// is the old one and not something else of that name in scope.
fn renamed_identifier(e: &CompileError, source: &Source) -> Option<Answer> {
    let old = source.slice(e.start, e.end);

    if let Some((_, new)) = RENAMED_IDENTIFIER_TABLE.iter().find(|(o, _)| *o == old) {
        return Some(Answer::Edit {
            start: e.start,
            end: e.end,
            text: (*new).into(),
        });
    }

    let (_, new) = RENAMED_CALL_TABLE.iter().find(|(o, _)| *o == old)?;
    let at = source
        .tokens
        .iter()
        .position(|t| t.span.start as usize == e.start)?;
    let [_, open, close] = source.tokens.get(at..at + 3)? else {
        return None;
    };

    if open.tok != Tok::Punct(P::LParen) || close.tok != Tok::Punct(P::RParen) {
        return None;
    }

    Some(Answer::Edit {
        start: e.start,
        end: close.span.end as usize,
        text: (*new).into(),
    })
}

/// Named arguments that were renamed: the procedure's argument name, then the new one.
const RENAMED_ARGUMENT_TABLE: &[(&str, &str)] = &[
    ("follow_symlinks", "follow_directory_symlinks"),
    ("initialized", "initialize"),
];

/// Named arguments that were renamed (`file_list(p, follow_symlinks = f)`, `NewArray(n, T, initialized = x)`).
const RENAMED_ARGUMENTS: Migration = Migration {
    name: "renamed-arguments",
    summary: "`file_list(..., follow_symlinks = f)` is `follow_directory_symlinks = f`, `NewArray(..., initialized = x)` is `initialize = x`",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["call-mismatch", "deprecated-use"],
        answer: renamed_argument,
        candidate: |text| {
            RENAMED_ARGUMENT_TABLE
                .iter()
                .any(|(old, _)| named_argument(text, old))
        },
    },
};

/// The error points at the value of a named argument the procedure no longer has; the name is
/// the two tokens before it (`name =`). A deprecation warning points at the whole argument, so
/// the name is where it starts.
fn renamed_argument(e: &CompileError, source: &Source) -> Option<Answer> {
    let at = source
        .tokens
        .iter()
        .position(|t| t.span.start as usize == e.start)?;
    let pair = if e.code == "deprecated-use" {
        source.tokens.get(at..at + 2)?
    } else {
        source.tokens.get(at.checked_sub(2)?..at)?
    };
    let [name, eq] = pair else {
        return None;
    };
    let Tok::Ident(old) = &name.tok else {
        return None;
    };

    if eq.tok != Tok::Punct(P::Eq) {
        return None;
    }

    let (_, new) = RENAMED_ARGUMENT_TABLE
        .iter()
        .find(|(o, _)| *o == old.as_str())?;

    Some(Answer::Edit {
        start: name.span.start as usize,
        end: name.span.end as usize,
        text: (*new).into(),
    })
}

/// Allocator parameters (`New(T, allocator = a)`) were removed; the allocator goes in the
/// context arguments: `New(T,, allocator = a)`.
const ALLOCATOR_CONTEXT_ARGUMENT: Migration = Migration {
    name: "allocator-context-argument",
    summary: "`f(x, allocator = a)` passes the allocator in the context: `f(x,, allocator = a)`",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["call-mismatch"],
        answer: allocator_argument,
        candidate: |text| named_argument(text, "allocator"),
    },
};

/// The error points at the value of a named argument the procedure no longer has. When that
/// argument is `allocator = ...` among the ordinary arguments, it moves to the end of the list
/// after `,,`, which makes it a context argument: `f(a, allocator = x, b = 1)` becomes
/// `f(a, b = 1,, allocator = x)`, since everything after `,,` is a context argument.
fn allocator_argument(e: &CompileError, source: &Source) -> Option<Answer> {
    let tokens = source.tokens;
    let value = tokens
        .iter()
        .position(|t| t.span.start as usize == e.start)?;
    let [.., before, name, eq] = tokens.get(..value)? else {
        return None;
    };
    let is = |t: &Token, p: P| t.tok == Tok::Punct(p);
    // The argument follows a comma, or the call's `(` when it is the first one.
    let first = is(before, P::LParen);

    if !is(eq, P::Eq)
        || !matches!(&name.tok, Tok::Ident(n) if n.as_str() == "allocator")
        || !(first || is(before, P::Comma))
    {
        return None;
    }

    let comma = before;
    let call = calls_containing(tokens, e.start).into_iter().next()?;
    // Already after `,,`: the error is about something else.
    let double_comma = |range: &[Token]| {
        range
            .windows(2)
            .any(|w| is(&w[0], P::Comma) && is(&w[1], P::Comma))
    };

    if double_comma(&tokens[call.open..value]) {
        return None;
    }

    // The argument ends at the next comma at the call's own depth, or at its `)`.
    let mut depth = 0usize;
    let mut end = call.close;

    for (i, t) in tokens.iter().enumerate().take(call.close).skip(value) {
        match t.tok {
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                depth += 1;
            }
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth = depth.saturating_sub(1),
            Tok::Punct(P::Comma) if depth == 0 => {
                end = i;
                break;
            }
            _ => {}
        }
    }

    if double_comma(&tokens[end..call.close]) {
        return None;
    }

    let argument_end = tokens[end].span.start as usize;
    let list_end = tokens[call.close].span.start as usize;
    let rest = source.slice(argument_end, list_end);

    if first {
        // Nothing before it: the rest of the list, then `,,` and the argument.
        let rest = rest.strip_prefix(',').unwrap_or(rest).trim_start();
        let argument = source.slice(name.span.start as usize, argument_end);

        return Some(Answer::Edit {
            start: comma.span.end as usize,
            end: list_end,
            text: format!("{rest},, {argument}"),
        });
    }

    let argument = source.slice(comma.span.end as usize, argument_end);

    Some(Answer::Edit {
        start: comma.span.start as usize,
        end: list_end,
        text: format!("{rest},,{argument}"),
    })
}

/// Modules shipped under a versioned folder name (`freetype-2.12.1`) dropped the version.
const VERSIONED_MODULE_IMPORT: Migration = Migration {
    name: "versioned-module-import",
    summary: "`#import \"name-1.2.3\"` of a module now shipped as `name`",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["module-not"],
        answer: versioned_import,
        candidate: versioned_import_candidate,
    },
};

/// Whether an `#import` names a module with a version, such as `"freetype-2.12.1"`.
fn versioned_import_candidate(text: &str) -> bool {
    text.lines().filter(|l| l.contains("#import")).any(|line| {
        line.split('"')
            .skip(1)
            .step_by(2)
            .any(|name| name.rsplit_once('-').is_some_and(|(_, v)| is_version(v)))
    })
}

/// Whether `text` is dot-separated digits (`2.12.1`).
fn is_version(text: &str) -> bool {
    !text.is_empty()
        && text
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// A missing `name-<digits>[.<digits>...]` import where `name` exists becomes `name`.
fn versioned_import(e: &CompileError, source: &Source) -> Option<Answer> {
    let span = source.slice(e.start, e.end);
    let open = span.find('"')?;
    let close = span[open + 1..].find('"')? + open + 1;
    let name = &span[open + 1..close];
    let (base, version) = name.rsplit_once('-')?;

    if !is_version(version) || base.is_empty() || !source.module_exists(base) {
        return None;
    }

    Some(Answer::Edit {
        start: e.start + open + 1,
        end: e.start + close,
        text: base.to_string(),
    })
}

/// Modules removed from the standard distribution: what to use instead.
const REMOVED_MODULES: Migration = Migration {
    name: "removed-modules",
    summary: "`#import \"Render\"` names a module that no longer exists; says where its parts went",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["module-not"],
        answer: removed_module,
        candidate: |text| text.contains("\"Render\""),
    },
};

/// An import of a missing module that was removed: no rewrite can say which of its parts the
/// program uses, so the note says where they live now.
fn removed_module(e: &CompileError, source: &Source) -> Option<Answer> {
    let span = source.slice(e.start, e.end);
    let message = if span.contains("\"Render\"") {
        "the `Render` module was removed; its font drawing (`Dynamic_Font`) is in `Simp`"
    } else {
        return None;
    };

    Some(Answer::Manual {
        start: e.start,
        end: e.end,
        message: message.into(),
    })
}

/// `Extensions/Long_Double` gave way to the built-in `float128`.
const LONG_DOUBLE_MODULE: Migration = Migration {
    name: "long-double-module",
    summary: "`#import \"Extensions/Long_Double\"` and its `Long_Double` are the built-in `float128`",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["module-not", "unknown-identifier"],
        answer: long_double_module,
        candidate: |text| {
            ["Long_Double", "LONG_DOUBLE_IS_WIDE", "Jaic_Extensions"]
                .iter()
                .any(|n| has_word(text, n))
        },
    },
};

/// The import of the removed module goes, with the line it was on; then each name it declared,
/// now unknown, becomes what it stood for with a `float128`.
fn long_double_module(e: &CompileError, source: &Source) -> Option<Answer> {
    let span = source.slice(e.start, e.end);

    if e.code == "module-not" {
        if !span.contains("\"Extensions/Long_Double\"") && !span.contains("\"Jaic_Extensions\"") {
            return None;
        }

        let rest = source.text.get(e.end..)?;
        let mut end = e.end + rest.find(';')? + 1;

        for newline in ["\r\n", "\n"] {
            if source.text[end..].starts_with(newline) {
                end += newline.len();
                break;
            }
        }

        return Some(Answer::Edit {
            start: e.start,
            end,
            text: String::new(),
        });
    }

    let text = match span {
        "Long_Double" => "float128",
        // float128 is always wider than float64.
        "LONG_DOUBLE_IS_WIDE" => "true",
        _ => return None,
    };

    Some(Answer::Edit {
        start: e.start,
        end: e.end,
        text: text.into(),
    })
}

/// `ifx c a; else b` ended the then-expression with a `;`.
const IFX_SEMICOLON_BEFORE_ELSE: Migration = Migration {
    name: "ifx-semicolon-before-else",
    summary: "`ifx c a; else b` is `ifx c a else b`",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["parse-expected-token"],
        answer: ifx_semicolon,
        candidate: |text| ifx_semicolon_before_else(text),
    },
};

/// The parse error says it found a `;` where an expression continues, and is reported at the
/// start of the enclosing statement; the first `;` after that is the one. When `else` follows it
/// and an `ifx` with no `else` of its own opens the same expression, the `;` goes.
fn ifx_semicolon(e: &CompileError, source: &Source) -> Option<Answer> {
    let tokens = source.tokens;
    let from = tokens.iter().position(|t| t.span.end as usize > e.start)?;
    let semi = from
        + tokens[from..]
            .iter()
            .position(|t| t.tok == Tok::Punct(P::Semi))?;

    if !e.message.ends_with("found `;`")
        || !matches!(&tokens.get(semi + 1)?.tok, Tok::Ident(n) if n.as_str() == "else")
    {
        return None;
    }

    // Walk back through the expression: nested brackets are skipped, and the walk ends at the
    // statement's start or the bracket that holds the expression.
    let mut depth = 0usize;

    for t in tokens[..semi].iter().rev() {
        match &t.tok {
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth += 1,
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                depth = depth.checked_sub(1)?;
            }
            Tok::Punct(P::Semi) if depth == 0 => return None,
            Tok::Ident(n) if depth == 0 && n.as_str() == "else" => return None,
            Tok::Ident(n) if depth == 0 && n.as_str() == "ifx" => {
                return Some(Answer::Edit {
                    start: tokens[semi].span.start as usize,
                    end: tokens[semi].span.end as usize,
                    text: String::new(),
                });
            }
            _ => {}
        }
    }

    None
}

/// `table_find` returned `(value, found)` and now returns `(found, value)`.
const TABLE_FIND_RESULT_ORDER: Migration = Migration {
    name: "table-find-result-order",
    summary: "`value, found := table_find(t, k)` is `found, value := table_find(t, k)`",
    ambiguous: false,
    detect: Detect::Error {
        codes: &["type-mismatch", "cannot-iterate-over", "value-type"],
        answer: table_find_order,
        candidate: |text| has_word(text, "table_find"),
    },
};

/// The error is the proof that the order is the old one: a name taken as the first result is
/// used as a `bool` where something else is wanted (`return value;`, `for value`), or the second
/// is used where a `bool` is wanted (`if found`). A file written for the old order uses it
/// throughout, and a later declaration may show no error until an earlier one is fixed, so every
/// `table_find` declaration of the file is swapped together. A table whose values are `bool`
/// type-checks either way, so it is never rewritten without such an error.
fn table_find_order(e: &CompileError, source: &Source) -> Option<Answer> {
    let tokens = source.tokens;
    let name = source.slice(e.start, e.end);
    let at = tokens
        .iter()
        .position(|t| t.span.start as usize == e.start)?;
    let first = e.message.contains("`bool`") && !e.message.contains("expected `bool`")
        || e.message.ends_with("type bool");
    let second = e.message.contains("expected `bool`")
        || e.message.ends_with("cannot be used as a condition");

    if !matches!(&tokens[at].tok, Tok::Ident(_)) || !(first || second) {
        return None;
    }

    let is = |t: &Token, p: P| t.tok == Tok::Punct(p);
    let ident = |t: &Token| match &t.tok {
        Tok::Ident(n) => Some(n.as_str().to_string()),
        _ => None,
    };
    let declarations: Vec<&[Token]> = tokens
        .windows(6)
        .filter(|w| {
            ident(&w[0]).is_some()
                && ident(&w[2]).is_some()
                && is(&w[1], P::Comma)
                && (is(&w[3], P::ColonEq) || is(&w[3], P::Eq))
                && ident(&w[4]).as_deref() == Some("table_find")
                && is(&w[5], P::LParen)
        })
        .collect();
    let shown = declarations.iter().any(|w| {
        (w[0].span.start as usize) < e.start
            && ident(if first {
                &w[0]
            } else {
                &w[2]
            })
            .as_deref()
                == Some(name)
    });

    if !shown {
        return None;
    }

    let start = declarations.first()?[0].span.start as usize;
    let end = declarations.last()?[2].span.end as usize;
    let mut text = String::new();
    let mut done = start;

    for w in &declarations {
        let (a, b) = (&w[0], &w[2]);

        text.push_str(source.slice(done, a.span.start as usize));
        text.push_str(source.slice(b.span.start as usize, b.span.end as usize));
        text.push_str(source.slice(a.span.end as usize, b.span.start as usize));
        text.push_str(source.slice(a.span.start as usize, a.span.end as usize));
        done = b.span.end as usize;
    }

    Some(Answer::Edit {
        start,
        end,
        text,
    })
}

/// `#place a;` before a member put it at the offset of `a`; `#overlay(a)` does the same.
const PLACE_DIRECTIVE: Migration = Migration {
    name: "place-directive",
    summary: "`#place a;` before a struct member is `#overlay(a)`",
    ambiguous: false,
    detect: Detect::Tokens(place_directive),
};

/// `#place name;` becomes `#overlay(name)`. The directive means nothing else, so every
/// occurrence with a plain member name is rewritten.
fn place_directive(source: &Source) -> Vec<Answer> {
    source
        .tokens
        .windows(3)
        .filter_map(|w| {
            let [place, name, semi] = w else {
                return None;
            };

            if place.tok.directive() != Some("place")
                || !matches!(name.tok, Tok::Ident(_))
                || semi.tok != Tok::Punct(P::Semi)
            {
                return None;
            }

            Some(Answer::Edit {
                start: place.span.start as usize,
                end: semi.span.end as usize,
                text: format!(
                    "#overlay({})",
                    source.slice(name.span.start as usize, name.span.end as usize)
                ),
            })
        })
        .collect()
}

/// `<<p` read the value a pointer points to; `p.*` does the same.
const PREFIX_DEREFERENCE: Migration = Migration {
    name: "prefix-dereference",
    summary: "`<<p` is `p.*`, and `<<cast(*T) p` is `(cast(*T) p).*`",
    ambiguous: false,
    detect: Detect::Tokens(prefix_dereference),
};

/// `free(*value, Json_Decoded)` and its Toml, Csv and Protobuf forms became `free_json(*value)`
/// and its siblings.
const DECODED_MARKER_FREE: Migration = Migration {
    name: "decoded-marker-free",
    summary: "`free(*v, Json_Decoded)` is `free_json(*v)`, likewise `free_toml`, `free_csv` and `free_protobuf`",
    ambiguous: false,
    detect: Detect::Tokens(decoded_marker_free),
};

/// The format a decoder marker names, as the suffix of the procedure that replaced it.
fn marker_format(name: &str) -> Option<&'static str> {
    match name {
        "Json_Decoded" => Some("json"),
        "Toml_Decoded" => Some("toml"),
        "Csv_Decoded" => Some("csv"),
        "Protobuf_Decoded" => Some("protobuf"),
        _ => None,
    }
}

/// A call `free(args, Marker)` or `M.free(args, M.Marker)` whose last argument is a decoder
/// marker loses the marker, and its callee takes the format's name. The marker is not valid
/// anywhere else, so every such call is rewritten.
fn decoded_marker_free(source: &Source) -> Vec<Answer> {
    let tokens = source.tokens;
    let mut answers = Vec::new();

    for (at, t) in tokens.iter().enumerate() {
        let Tok::Ident(name) = &t.tok else {
            continue;
        };
        let Some(format) = marker_format(name.as_str()) else {
            continue;
        };

        // The marker ends the argument list and follows a comma, with an optional `Module.`.
        let mut first = at;

        if first >= 2
            && tokens[first - 1].tok == Tok::Punct(P::Dot)
            && matches!(tokens[first - 2].tok, Tok::Ident(_))
        {
            first -= 2;
        }

        let closes = tokens
            .get(at + 1)
            .is_some_and(|n| n.tok == Tok::Punct(P::RParen));

        if !closes || first == 0 || tokens[first - 1].tok != Tok::Punct(P::Comma) {
            continue;
        }

        let comma = first - 1;
        let Some(open) = open_paren(tokens, at + 1) else {
            continue;
        };
        let Some(callee) = open.checked_sub(1) else {
            continue;
        };

        if !matches!(&tokens[callee].tok, Tok::Ident(n) if n.as_str() == "free") || comma == open {
            continue;
        }

        answers.push(Answer::Edit {
            start: tokens[callee].span.start as usize,
            end: tokens[callee].span.end as usize,
            text: format!("free_{format}"),
        });
        answers.push(Answer::Edit {
            start: tokens[comma - 1].span.end as usize,
            end: t.span.end as usize,
            text: String::new(),
        });
    }

    answers
}

/// The `(` that the `)` at `close` closes.
fn open_paren(tokens: &[Token], close: usize) -> Option<usize> {
    let mut depth = 0usize;

    for i in (0..=close).rev() {
        match tokens[i].tok {
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth += 1,
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                depth = depth.checked_sub(1)?;

                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }

    None
}

/// Words after which `<<` starts an operand instead of shifting the value before it.
const OPERAND_KEYWORDS: &[&str] = &[
    "return", "if", "ifx", "then", "else", "while", "case", "defer", "xx", "cast",
];

/// Every prefix `<<` becomes the postfix `.*`. The operand is a name followed by member
/// accesses, calls, indexes and `.*`, and takes the postfix directly (`<<s.n` is `s.n.*`); any
/// other operand (`cast(*T) p`, `-p`) goes in parentheses, as the compiler's warning suggests.
/// A `<<` after a value is a shift and stays.
fn prefix_dereference(source: &Source) -> Vec<Answer> {
    let tokens = source.tokens;
    let mut answers = Vec::new();
    let mut i = 0;

    for _ in 0..tokens.len() {
        if i >= tokens.len() {
            break;
        }

        if tokens[i].tok == Tok::Punct(P::Shl)
            && starts_operand(tokens, i)
            && let Some(done) = dereferenced(source, i)
        {
            answers.push(Answer::Edit {
                start: tokens[i].span.start as usize,
                end: tokens[done.end - 1].span.end as usize,
                text: done.text,
            });
            i = done.end;
        } else {
            i += 1;
        }
    }

    answers
}

/// Whether the token at `at` begins an operand, so a `<<` there is a prefix and not a shift.
fn starts_operand(tokens: &[Token], at: usize) -> bool {
    let Some(prev) = at.checked_sub(1).map(|i| &tokens[i]) else {
        return true;
    };
    let keyword = |i: usize| matches!(&tokens[i].tok, Tok::Ident(n) if OPERAND_KEYWORDS.contains(&n.as_str()));

    match &prev.tok {
        Tok::Ident(_) => keyword(at - 1),
        Tok::Punct(P::RBrace) => tokens[at].newline_before,
        Tok::Punct(P::RParen) => {
            // `cast(*T) <<p` and `if (c) <<p = v;`: the parentheses belong to a keyword. After
            // `return (a) << b` the group is a value.
            let mut depth = 0usize;

            for (i, t) in tokens[..at].iter().enumerate().rev() {
                match t.tok {
                    Tok::Punct(P::RParen) => depth += 1,
                    Tok::Punct(P::LParen) => {
                        depth -= 1;

                        if depth == 0 {
                            return i.checked_sub(1).is_some_and(|k| {
                                matches!(&tokens[k].tok, Tok::Ident(n)
                                    if matches!(n.as_str(), "cast" | "if" | "ifx" | "while" | "case"))
                            });
                        }
                    }
                    _ => {}
                }
            }

            false
        }
        Tok::Punct(P::RBracket | P::DotStar | P::Question) => false,
        Tok::Punct(_) => true,
        _ => false,
    }
}

/// An operand read from the tokens: where it ends (exclusive), its text with every `<<` in the
/// operand rewritten, and whether `.*` can follow it without parentheses.
struct Operand {
    end: usize,
    text: String,
    postfix: bool,
}

/// The index after the bracket group that opens at `open`.
fn group_end(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0usize;

    for (i, t) in tokens.iter().enumerate().skip(open) {
        match t.tok {
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                depth += 1;
            }
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => {
                depth = depth.checked_sub(1)?;

                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
    }

    None
}

/// The rewrite of the `<<` at `at` and its operand, or `None` for an operand this does not read.
fn dereferenced(source: &Source, at: usize) -> Option<Operand> {
    let inner = operand(source, at + 1)?;
    let text = if inner.postfix {
        format!("{}.*", inner.text)
    } else {
        format!("({}).*", inner.text)
    };

    Some(Operand {
        end: inner.end,
        text,
        postfix: true,
    })
}

/// The unary expression that starts at token `at`.
fn operand(source: &Source, at: usize) -> Option<Operand> {
    let tokens = source.tokens;
    let first = tokens.get(at)?;
    // A prefix operator or cast: its own text, then the operand after it.
    let prefixed = |operator_end: usize| -> Option<Operand> {
        let inner = operand(source, operator_end)?;
        let head = source.slice(
            first.span.start as usize,
            tokens[operator_end].span.start as usize,
        );

        Some(Operand {
            end: inner.end,
            text: format!("{head}{}", inner.text),
            postfix: false,
        })
    };

    match &first.tok {
        Tok::Punct(P::Shl) => dereferenced(source, at),
        Tok::Punct(P::Minus | P::Plus | P::Bang | P::Tilde | P::Star) => prefixed(at + 1),
        Tok::Ident(n) if matches!(n.as_str(), "cast" | "xx") => {
            let mut next = at + 1;

            // Flags: `cast,trunc(T) x`.
            while tokens.get(next)?.tok == Tok::Punct(P::Comma)
                && matches!(tokens.get(next + 1)?.tok, Tok::Ident(_))
            {
                next += 2;
            }

            if n.as_str() == "cast" {
                if tokens.get(next)?.tok != Tok::Punct(P::LParen) {
                    return None;
                }

                next = group_end(tokens, next)?;
            }

            prefixed(next)
        }
        Tok::Ident(n)
            if !OPERAND_KEYWORDS.contains(&n.as_str())
                && !matches!(n.as_str(), "inline" | "no_inline" | "for") =>
        {
            Some(plain(source, at, postfix_chain(source, at + 1)?))
        }
        Tok::Punct(P::LParen) => {
            let end = group_end(tokens, at)?;

            Some(plain(source, at, postfix_chain(source, end)?))
        }
        _ => None,
    }
}

/// An operand of the tokens `start..end` that is already a postfix chain.
fn plain(source: &Source, start: usize, end: usize) -> Operand {
    let from = source.tokens[start].span.start as usize;
    let to = source.tokens[end - 1].span.end as usize;

    Operand {
        end,
        text: source.slice(from, to).to_string(),
        postfix: true,
    }
}

/// The index after the member accesses, calls, indexes and `.*` that follow the token before
/// `at`. A call or index must start on the line of what it follows.
fn postfix_chain(source: &Source, mut at: usize) -> Option<usize> {
    let tokens = source.tokens;

    for _ in 0..tokens.len() {
        let Some(t) = tokens.get(at) else {
            break;
        };

        match &t.tok {
            Tok::Punct(P::DotStar) => at += 1,
            Tok::Punct(P::Dot) if matches!(tokens.get(at + 1)?.tok, Tok::Ident(_)) => at += 2,
            Tok::Punct(P::LParen | P::LBracket) if !t.newline_before => {
                at = group_end(tokens, at)?;
            }
            _ => break,
        }
    }

    Some(at)
}

/// A call's tokens: the procedure's name, `(` and the matching `)`.
struct Call {
    callee: usize,
    open: usize,
    close: usize,
}

impl Call {
    /// How many arguments are between the parentheses (commas at depth one, plus one).
    fn arguments(&self, tokens: &[Token]) -> usize {
        if self.close == self.open + 1 {
            return 0;
        }

        let mut depth = 0usize;
        let mut count = 1;

        for t in &tokens[self.open + 1..self.close] {
            match t.tok {
                Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                    depth += 1;
                }
                Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth = depth.saturating_sub(1),
                Tok::Punct(P::Comma) if depth == 0 => count += 1,
                _ => {}
            }
        }

        count
    }
}

/// The calls (a name directly followed by parentheses) that hold `offset` in their name or their
/// parentheses, innermost first. `cast(float) x` and `xx (y)` are calls here too; callers pick
/// the callee they want by name.
fn calls_containing(tokens: &[Token], offset: usize) -> Vec<Call> {
    let mut open_parens: Vec<usize> = Vec::new();
    let mut calls = Vec::new();

    for (i, t) in tokens.iter().enumerate() {
        match t.tok {
            Tok::Punct(P::LParen) => open_parens.push(i),
            Tok::Punct(P::RParen) => {
                let Some(open) = open_parens.pop() else {
                    continue;
                };
                let Some(callee) = open.checked_sub(1) else {
                    continue;
                };

                if !matches!(tokens[callee].tok, Tok::Ident(_)) {
                    continue;
                }

                // A qualified callee (`Math.make_vector3(`) starts at its first name.
                let mut head = callee;

                while head >= 2
                    && tokens[head - 1].tok == Tok::Punct(P::Dot)
                    && matches!(tokens[head - 2].tok, Tok::Ident(_))
                {
                    head -= 2;
                }

                if (tokens[head].span.start as usize) <= offset && offset < t.span.end as usize {
                    calls.push(Call {
                        callee,
                        open,
                        close: i,
                    });
                }
            }
            _ => {}
        }
    }

    calls.sort_by_key(|c| c.close - c.open);
    calls
}
