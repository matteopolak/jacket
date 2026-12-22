//! Deciding a file-level `#if` from its text, before a token of its condition is made.
//!
//! The condition of an `#if` that only compares `OS`, `CPU` and `ARCHITECTURE` with tags is read
//! as it stands in the source, the way `conditions::fold_or` reads its tokens, and the lexer makes
//! `#if true {` or `#if false {` of it: the comparison is not made into tokens, interned or parsed,
//! whether its block is kept or stepped over. A condition this cannot read in full, in the same
//! way, is lexed as any other and decided from its tokens.
use super::Tok;
use super::api::PlatformTarget;
use super::scan::{Lexer, is_ident_char, is_ident_start};
use crate::intern::{Local, Sym};

/// The most tokens a condition may have for `condition_before_brace` to decide it.
const MOST_TOKENS: usize = 63;

/// A condition read from the text: its value, where it ends and where its block begins.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct RawIf {
    pub(super) value: bool,
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) brace: usize,
}

/// The condition that starts at `from` (just after `#if`) and the `{` that follows it, decided for
/// `target`; `None` when the text is anything but such a condition.
pub(super) fn read(src: &[u8], from: usize, target: PlatformTarget) -> Option<RawIf> {
    let mut reader = Reader {
        src,
        at: from,
        tokens: 0,
        target,
        tok_end: from,
        expr_end: from,
    };

    reader.space();
    let start = reader.at;
    let value = reader.or()?;
    let end = reader.expr_end;

    reader.space();

    (reader.src.get(reader.at) == Some(&b'{') && reader.tokens <= MOST_TOKENS).then_some(RawIf {
        value,
        start,
        end,
        brace: reader.at,
    })
}

struct Reader<'a> {
    src: &'a [u8],
    at: usize,
    /// How many tokens the text so far makes.
    tokens: usize,
    target: PlatformTarget,
    /// Where the last token ends, before the space after it.
    tok_end: usize,
    /// Where the last test ends as the parser spans it: at its last token, but a parenthesized
    /// test (negated or not) ends where the test inside does, before the `)`.
    expr_end: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while matches!(self.src.get(self.at), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    /// Past `text` and the space after it, when the text is next.
    fn eat(&mut self, text: &str) -> bool {
        if self.src[self.at..].starts_with(text.as_bytes()) {
            self.at += text.len();
            self.tokens += 1;
            self.tok_end = self.at;
            self.space();

            return true;
        }

        false
    }

    fn ident(&mut self) -> Option<&str> {
        let from = self.at;

        if !self.src.get(from).copied().is_some_and(is_ident_start) || self.src[from] >= 0x80 {
            return None;
        }

        while self.src.get(self.at).copied().is_some_and(is_ident_char) {
            if self.src[self.at] >= 0x80 {
                return None;
            }

            self.at += 1;
        }

        self.tokens += 1;
        self.tok_end = self.at;

        let name = std::str::from_utf8(&self.src[from..self.at]).ok();

        self.space();
        name
    }

    fn or(&mut self) -> Option<bool> {
        let mut value = self.and()?;

        while self.eat("||") {
            value |= self.and()?;
        }

        Some(value)
    }

    fn and(&mut self) -> Option<bool> {
        let mut value = self.test()?;

        while self.eat("&&") {
            value &= self.test()?;
        }

        Some(value)
    }

    /// `!(..)`, `(..)` or `OS == .TAG` / `CPU != .TAG`, as `conditions::fold_test` reads them.
    fn test(&mut self) -> Option<bool> {
        if self.src.get(self.at) == Some(&b'!') && self.src.get(self.at + 1) != Some(&b'=') {
            self.at += 1;
            self.tokens += 1;
            self.space();

            if !self.eat("(") {
                return None;
            }

            let value = self.or()?;
            let inner_end = self.expr_end;

            if !self.eat(")") {
                return None;
            }

            self.expr_end = inner_end;

            return Some(!value);
        }

        if self.eat("(") {
            let value = self.or()?;
            let inner_end = self.expr_end;

            // The parser's span of a parenthesized test ends where the test inside does.
            if !self.eat(")") {
                return None;
            }

            self.expr_end = inner_end;

            return Some(value);
        }

        let name = self.ident()?.to_string();
        let equal = if self.eat("==") {
            true
        } else if self.eat("!=") {
            false
        } else {
            return None;
        };

        if !self.eat(".") {
            return None;
        }

        let tag = self.ident()?.to_string();

        // A further `.member`, call or index would make this something else.
        if matches!(self.src.get(self.at), Some(b'.' | b'(' | b'[')) {
            return None;
        }

        self.expr_end = self.tok_end;
        self.target.compare(&name, &tag, equal)
    }
}

impl Lexer<'_> {
    /// At the `#if` just pushed: decides it from the text when it is a platform condition followed
    /// by `{`, and makes `true` or `false` of the condition, leaving the lexer at the `{`.
    pub(super) fn raw_if(&mut self, local: &mut Option<&mut Local<'_>>) {
        let Some(target) = self.platform else {
            return;
        };

        if self.opaque_braces != 0 || self.raw_if_off() {
            return;
        }

        let Some(found) = read(self.src, self.at, target) else {
            return;
        };

        let word = if found.value {
            "true"
        } else {
            "false"
        };
        let sym = match local {
            Some(local) => local.intern(word),
            None => Sym::intern(word),
        };
        let newline = self.src[self.at..found.start].contains(&b'\n');
        let brace_newline = self.src[found.end..found.brace].contains(&b'\n');

        self.newline = newline;
        self.at = found.end;
        self.push(Tok::Ident(sym), found.start);
        self.at = found.brace;
        self.newline = brace_newline;
        self.forced = Some(found.value);
    }

    /// The test setting that makes the lexer read every condition from its tokens.
    #[cfg(test)]
    fn raw_if_off(&self) -> bool {
        super::platform_tests::RAW_IF_OFF.with(std::cell::Cell::get)
    }

    #[cfg(not(test))]
    fn raw_if_off(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::super::conditions::fold_or;
    use super::super::{PlatformTarget, Tok, lex};
    use super::read;
    use crate::source::FileId;

    const fn target(
        os: &'static str,
        cpu: &'static str,
        architecture: &'static str,
    ) -> PlatformTarget {
        PlatformTarget {
            os,
            cpu,
            architecture,
        }
    }

    const TARGETS: [PlatformTarget; 11] = [
        target("LINUX", "X64", "X64"),
        target("LINUX", "ARM64", "ARM64"),
        target("LINUX", "CUSTOM", "X86"),
        target("LINUX", "CUSTOM", "ARM"),
        target("LINUX", "CUSTOM", "S390X"),
        target("LINUX", "CUSTOM", "POWERPC64"),
        target("MACOS", "ARM64", "ARM64"),
        target("MACOS", "X64", "X64"),
        target("WINDOWS", "X64", "X64"),
        target("ANDROID", "ARM64", "ARM64"),
        target("WASI", "CUSTOM", "WASM32"),
    ];

    fn jai_files(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };

        for entry in read.flatten() {
            let path = entry.path();

            if path.is_dir() {
                jai_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "jai") {
                out.push(path);
            }
        }
    }

    /// What `condition_before_brace` makes of the condition `text` (up to its `{`): the tokens
    /// read whole, at most 63 of them, folded for `target`.
    fn from_tokens(text: &str, target: PlatformTarget) -> Option<bool> {
        let source = format!("#if {text}");
        let tokens = lex(FileId(0), &source).ok()?;
        let brace = tokens
            .iter()
            .position(|t| t.tok == Tok::Punct(super::super::punct::P::LBrace))?;
        let condition = &tokens[1..brace];
        let mut at = 0;
        let value = fold_or(condition, &mut at, target)?;

        (at == condition.len() && condition.len() <= 63).then_some(value)
    }

    /// Every `#if` of the standard library that is followed by its `{` on its line: the text and the
    /// tokens agree on what they decide, for every target, and the text decides all of those of the
    /// bindings (POSIX, Windows and the rest).
    #[test]
    fn the_text_of_a_condition_decides_what_its_tokens_decide() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");
        let mut files = Vec::new();

        // Miri reads one folder of bindings' users: the whole library takes it far too long.
        let root = if cfg!(miri) {
            root.join("POSIX")
        } else {
            root
        };

        jai_files(&root, &mut files);

        if cfg!(miri) {
            files.truncate(1);
        }

        let (mut conditions, mut decided_by_text, mut undecided_by_tokens) = (0, 0, 0);

        for path in &files {
            let text = std::fs::read_to_string(path).unwrap();

            for line in text.lines() {
                let Some(at) = line.find("#if ") else {
                    continue;
                };
                let condition = &line[at + 4..];

                if !condition.trim_end().ends_with('{') {
                    continue;
                }

                for target in TARGETS {
                    let raw = read(condition.as_bytes(), 0, target).map(|r| r.value);
                    let tokens = from_tokens(condition, target);

                    conditions += 1;

                    if let Some(raw) = raw {
                        decided_by_text += 1;
                        assert_eq!(Some(raw), tokens, "{condition:?} for {target:?}");
                    } else if tokens.is_none() {
                        undecided_by_tokens += 1;
                    } else if path.to_string_lossy().contains("bindings") {
                        panic!("the bindings' {condition:?} is left to the tokens for {target:?}");
                    }
                }
            }
        }

        println!(
            "{conditions} readings, {decided_by_text} by text, {undecided_by_tokens} by neither"
        );
        assert!(cfg!(miri) || conditions > 5000, "{conditions} readings");
        // What the text declines on purpose (a parenthesized test on its own) is not in the bindings.
        assert!(
            cfg!(miri) || decided_by_text > 15_000,
            "{decided_by_text} by text"
        );
    }
}
