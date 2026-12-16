//! Names written in types, and the declarations they resolve to: what lets the site link a type
//! in a signature to the right page. The reading is `Reader::type_refs` in `model.rs`.
use std::path::PathBuf;

use super::model::{json, path};

/// One hop of a written name's alias chain. Repeated paths are ordered nearest first;
/// the site chooses the first hop whose declaration has a page.
#[derive(Debug, Default)]
pub(super) struct TypeRef {
    /// As written: `Table` or `Hash.Table`.
    pub path: String,
    pub file: PathBuf,
    pub line: usize,
    /// Where the declared name starts in `file`, 0 when it is not known.
    pub at: usize,
    /// This hop belongs to a private/internal/prelude scope.
    pub private: bool,
}

/// The names in a type as written, `Hash.Table` as one: `[3] Hash.Table(string, T)` has
/// `Hash.Table`, `string` and `T`. Directive identifiers are syntax: `*#Context` contributes no
/// declaration name. Names the type binds for itself are not references either: a `$T` and every
/// later use of `T` in it, a parameter's name in `(a: T)`, and a named argument's in `F(key = V)`.
pub(super) fn type_paths(ty: &str) -> Vec<Vec<String>> {
    let chars: Vec<char> = ty.chars().collect();
    let bound = bound_names(&chars);
    // The first character after the spaces from `at`.
    let after = |at: usize| {
        let at = (at..chars.len()).find(|&n| chars[n] != ' ')?;
        Some((chars[at], chars.get(at + 1).copied()))
    };
    let mut out = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        // Literal text is data, even when it happens to spell a declaration's name.
        if c == '"' {
            i += 1;

            while i < chars.len() {
                if chars[i] == '\\' {
                    i = (i + 2).min(chars.len());
                } else if chars[i] == '"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }

            continue;
        }

        // A comment is prose, whatever names it mentions.
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }

            continue;
        }

        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;

            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }

            i = (i + 2).min(chars.len());

            continue;
        }

        // A directive is language syntax, not a same-spelled declaration: #Context
        // must not resolve to a user type named Context. Its operands are still read.
        if c == '#' {
            i += 1;

            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }

            continue;
        }

        if c.is_ascii_digit() {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }

            continue;
        }

        if !(c.is_alphabetic() || c == '_') {
            i += 1;
            continue;
        }

        let baked = i > 0 && chars[i - 1] == '$';
        let first = i;
        // `.NONE` is a member of a type the context knows, not a name of its own; `..T` is variadic.
        let leading_dot = i > 0 && chars[i - 1] == '.' && !(i > 1 && chars[i - 2] == '.');
        let mut path = Vec::new();

        loop {
            let start = i;

            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }

            path.push(chars[start..i].iter().collect::<String>());
            let more = chars.get(i) == Some(&'.')
                && chars
                    .get(i + 1)
                    .is_some_and(|n| n.is_alphabetic() || *n == '_');

            if !more {
                break;
            }

            i += 1;
        }

        // `a: T` declares `a`; `key = V` names a parameter. `::`, `:=` and `==` are neither.
        let named_argument = matches!(after(i), Some(('=', next)) if next != Some('='))
            && chars[..first]
                .iter()
                .rev()
                .find(|c| **c != ' ')
                .is_some_and(|c| matches!(c, '(' | ','));
        let declares = matches!(after(i), Some((':', next)) if !matches!(next, Some(':' | '=')))
            || named_argument;

        // `cast,trunc(T) v`, `xx,no_check v` and `#library,system "name"`: a word after the comma of
        // a directive or an operator is a modifier. Several can follow one another.
        let modifier = path.len() == 1 && {
            let before: String = chars[..first].iter().collect();

            is_modifier(&before)
        };

        if !baked && !declares && !leading_dot && !modifier && !bound.contains(&path[0]) {
            out.push(path);
        }
    }

    out
}

/// Whether the text `before` a word ends with the comma that makes it a modifier of `cast`, `xx` or of a library
/// directive: `cast,`, `xx , ` and `#library,system,`, with other modifiers between.
fn is_modifier(before: &str) -> bool {
    let mut rest = before.trim_end();

    loop {
        let Some(head) = rest.strip_suffix(',') else {
            return false;
        };
        let head = head.trim_end();
        let word_start = head
            .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |at| at + 1);
        let word = &head[word_start..];
        let lead = &head[..word_start];

        if word == "cast" || word == "xx" {
            return !lead.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        }

        if lead.ends_with('#')
            && [
                "library",
                "system_library",
                "foreign_library",
                "foreign_system_library",
            ]
            .contains(&word)
        {
            return true;
        }

        // Another modifier of the same directive: `#library,system,no_dll`.
        if !word.is_empty() && lead.ends_with(',') {
            rest = lead.trim_end();
            continue;
        }

        return false;
    }
}

/// The names `$Name` and `$$Name` bind in a type written as `chars`.
fn bound_names(chars: &[char]) -> Vec<String> {
    let mut names = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] != '$' {
            i += 1;
            continue;
        }

        while chars.get(i) == Some(&'$') {
            i += 1;
        }

        let start = i;

        while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
            i += 1;
        }

        if i > start {
            names.push(chars[start..i].iter().collect());
        }
    }

    names
}

/// `,"refs":[["Hash.Table","Hash_Table/table.jai",12]]`, or nothing when no name resolved.
pub(super) fn refs_json(refs: &[TypeRef]) -> String {
    refs_named("refs", refs)
}

/// [`refs_json`] under another key.
pub(super) fn refs_named(key: &str, refs: &[TypeRef]) -> String {
    if refs.is_empty() {
        return String::new();
    }

    let rows: Vec<String> = refs
        .iter()
        .map(|r| {
            format!(
                "[{},{},{},{}]",
                json(&r.path),
                path(&r.file),
                r.line,
                r.private
            )
        })
        .collect();
    format!(",\"{key}\":[{}]", rows.join(","))
}
