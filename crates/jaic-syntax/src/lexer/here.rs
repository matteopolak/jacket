//! The header of a here-string (`#string,cr TAG`), read by the lexer and by tools that ask
//! which terminator a token has.
use std::ops::Range;

use super::scan::word_end;
use crate::diagnostics::Diagnostic;
use crate::source::{FileId, Span};

/// Terminators that name a language, matched case-insensitively. Editors highlight a
/// here-string ending in one of these as that language. The editor grammars are generated
/// from this list (`editors/lexicon.json`).
pub const LANGUAGE_TAGS: &[&str] = &[
    "WGSL",
    "GLSL",
    "VERT",
    "FRAG",
    "COMP",
    "GEOM",
    "TESC",
    "TESE",
    "HLSL",
    "MSL",
    "METAL",
    "SQL",
    "JSON",
    "HTML",
    "CSS",
    "JS",
    "JAVASCRIPT",
    "TS",
    "TYPESCRIPT",
    "PY",
    "PYTHON",
    "SH",
    "BASH",
    "SHELL",
    "C",
    "CPP",
    "OBJC",
    "RS",
    "RUST",
    "XML",
    "YAML",
    "YML",
    "TOML",
    "MD",
    "MARKDOWN",
    "LUA",
    "JAI",
];

/// What follows `#string` up to the end of the terminator word.
pub(super) struct Header {
    /// `,\%`: `\%` in the body becomes the format-string escape byte.
    pub escape_percent: bool,
    /// `,cr`: the body's line endings are `\r\n`.
    pub cr: bool,
    /// The first flag `#string` does not take.
    pub unknown: Option<Range<usize>>,
    /// The terminator's byte range in the source; empty when there is none.
    pub tag: Range<usize>,
    /// Where the header ends: just after the terminator word. The name may be on a later
    /// line than `#string`; the rest of its own line must be blank.
    pub end: usize,
}

impl Header {
    /// The error for a flag `#string` does not take, which `text` of `file` holds.
    pub(super) fn check_flags(&self, file: FileId, text: &str) -> Result<(), Diagnostic> {
        match &self.unknown {
            Some(flag) => Err(crate::directive_flags::unknown(
                "string",
                &text[flag.clone()],
                Span::new(file, flag.start, flag.end),
            )),
            None => Ok(()),
        }
    }
}

fn blanks(src: &[u8], mut at: usize) -> usize {
    while matches!(src.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }

    at
}

/// Skips what may sit between `#string`, its flags and its terminator name: whitespace,
/// line breaks and comments (`/* */` nests), so the name may start a later line.
fn gap(src: &[u8], mut at: usize) -> usize {
    loop {
        match (src.get(at), src.get(at + 1)) {
            (Some(b' ' | b'\t' | b'\r' | b'\n'), _) => at += 1,
            (Some(b'/'), Some(b'/')) => {
                while src.get(at).is_some_and(|&c| c != b'\n') {
                    at += 1;
                }
            }
            (Some(b'/'), Some(b'*')) => {
                let mut depth = 0usize;

                while at < src.len() {
                    if src[at..].starts_with(b"/*") {
                        depth += 1;
                        at += 2;
                    } else if src[at..].starts_with(b"*/") {
                        at += 2;
                        depth -= 1;

                        if depth == 0 {
                            break;
                        }
                    } else {
                        at += 1;
                    }
                }
            }
            _ => return at,
        }
    }
}

fn word(src: &[u8], at: usize) -> usize {
    word_end(src, at)
}

/// Reads the flags and the terminator from `at`, just after `#string`.
pub(super) fn header(src: &[u8], mut at: usize) -> Header {
    let (mut escape_percent, mut cr, mut unknown) = (false, false, None);

    loop {
        at = gap(src, at);

        if src.get(at) != Some(&b',') {
            break;
        }

        at = gap(src, at + 1);

        if src.get(at) == Some(&b'\\') {
            at += 1;
            escape_percent |= src.get(at) == Some(&b'%');
            // The escaped character, unless the file ends at the backslash.
            at = (at + 1).min(src.len());
        } else {
            let end = word(src, at);

            if &src[at..end] == b"cr" {
                cr = true;
            } else if at < end {
                unknown.get_or_insert(at..end);
            }

            at = end;
        }
    }

    let end = word(src, at);

    Header {
        escape_percent,
        cr,
        unknown,
        tag: at..end,
        end,
    }
}

/// The terminator of a here-string token's spelling (`#string,cr TAG\n...\nTAG`), or `None`
/// for any other token.
pub fn here_string_tag(spelling: &str) -> Option<&str> {
    let src = spelling.as_bytes();

    if src.first() != Some(&b'#') {
        return None;
    }

    let name = blanks(src, 1);
    let after = word(src, name);

    if &src[name..after] != b"string" {
        return None;
    }

    let tag = header(src, after).tag;
    (!tag.is_empty()).then(|| &spelling[tag])
}

/// Whether `tag` names a language an editor can highlight.
pub fn names_language(tag: &str) -> bool {
    LANGUAGE_TAGS.iter().any(|t| t.eq_ignore_ascii_case(tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_terminator_after_flags() {
        assert_eq!(here_string_tag("#string END\nx\nEND"), Some("END"));
        assert_eq!(
            here_string_tag("#string,cr WGSL\r\nx\r\nWGSL"),
            Some("WGSL")
        );
        assert_eq!(
            here_string_tag("# string , \\% , cr\tsql\nx\nsql"),
            Some("sql")
        );
        assert_eq!(here_string_tag("\"plain\""), None);
        assert_eq!(here_string_tag("#string"), None);
        assert_eq!(here_string_tag("#stringy X"), None);
    }

    #[test]
    fn known_tags_ignore_case_and_unknown_tags_do_not_count() {
        assert!(names_language("WGSL") && names_language("Json") && names_language("glsl"));
        assert!(!names_language("END") && !names_language("WGSL_SOURCE"));
    }
}
