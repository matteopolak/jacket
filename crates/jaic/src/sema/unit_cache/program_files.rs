//! What each of the program's own files shows the others, so a stored body of one file is
//! found again after an edit to the body of another.
//!
//! A file has two keys. Its **text key** is the hash of its text. Its **interface key** is the
//! hash of its tokens with every procedure body left out: the names, signatures, types and
//! constants that other files, and the bodies of other files, can depend on. It ignores comments
//! and spacing, but for a file with a macro or `#location`, which show others where things are.
//!
//! A file whose bodies could reach into other files counts its whole token list as interface:
//! one that has a macro, a polymorphic procedure or struct, `#modify`, `#insert`,
//! `#add_context`, `#code`, `#location`, a `#run`, a `#bake_*`, an `#assert`, or a constant
//! whose value is a call (`Pair :: Table(s64, s64);`, which makes the type the call returns).
//!
//! A program that runs its own code while it compiles takes every file's text as its
//! interface, since what ran may read any body. That is a program where some file calls a
//! procedure that a file declares, in the value of a constant, a `#if`, a `#run`, an `#insert`
//! or an `#assert`.
use std::hash::{Hash, Hasher};

use jaic_syntax::intern::Sym;
use jaic_syntax::lexer::{P, Tok, Token, lex};
use jaic_syntax::source::FileId;

use crate::fingerprint::Fingerprint;
use crate::sema::{Arc, Compiler, SourcePath};

/// The keys of one file of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::sema) struct FileKeys {
    /// The tokens other files can depend on.
    pub interface: u128,
    /// The whole text.
    pub text: u128,
    /// Whether the file has text this scan cannot read.
    pub executes: bool,
    /// Whether the file writes code that makes or rewrites declarations while a body is checked
    /// (`#insert`, `#modify`, `#code`, `#dynamic_specialize`, `#scope_caller` and the like): a
    /// body of such a file is checked each time.
    pub meta: bool,
    /// The procedures the file declares.
    pub declared: Vec<Sym>,
    /// The names the file calls where code runs while it compiles: in a constant, a `#if`, a
    /// `#run`, an `#insert` or an `#assert`.
    pub mentioned: Vec<Sym>,
}

impl Compiler {
    /// What the program's own files make, as far as they are loaded and while nothing may add
    /// more code: a hash of the path and interface of each of them (their text, where any file
    /// runs code at compile time). An edit inside a procedure body leaves it as it was. A file of
    /// the program that arrives later makes another key. `None` for a program a metaprogram or an
    /// editor shapes.
    pub(in crate::sema) fn program_key(&mut self) -> Option<Arc<str>> {
        if self.epochs.code_may_arrive || self.ed.is_live() {
            return None;
        }

        let files = self.src.files.len();

        if self.program_key_holds()
            && let Some((made_from, key)) = &mut self.pr.program_key
        {
            *made_from = files;

            return key.clone();
        }

        let mut own: Vec<(String, Arc<FileKeys>)> = Vec::new();
        let mut closed = true;
        // A test or an example may lie in the library's folder and is a program all the same.
        let main = self
            .ns
            .main_module
            .map_or_default(|m| self.ns.modules[m.0 as usize].files.clone());

        let listed: Vec<(SourcePath, FileId)> = self
            .src
            .files
            .iter()
            .map(|i| (i.path.clone(), i.id))
            .collect();

        for (source, id) in &listed {
            match source {
                SourcePath::File(path) => {
                    let canonical = self.src.canon(path);

                    if self.library_platform(&canonical).is_none() || main.contains(id) {
                        match self.program_file_keys(*id) {
                            Some(keys) => {
                                own.push((canonical.to_string_lossy().into_owned(), keys));
                            }
                            None => closed = false,
                        }
                    }
                }
                SourcePath::Virtual(_) => closed = false,
            }
        }

        let key = closed.then(|| {
            own.sort_by(|a, b| a.0.cmp(&b.0));

            let executes = runs_own_code(own.iter().map(|(_, keys)| &**keys));

            self.pr.program_text_is_key = executes;

            let mut h = crate::fxhash::FxHasher::default();

            for (path, keys) in &own {
                Hash::hash(path, &mut h);
                Hash::hash(
                    &if executes {
                        keys.text
                    } else {
                        keys.interface
                    },
                    &mut h,
                );
            }

            Arc::<str>::from(format!("{:x}", Hasher::finish(&h)))
        });

        self.pr.program_key = Some((files, key.clone()));
        key
    }

    /// Whether every file that arrived since the program key was made is one of the library, which
    /// the key does not name. `true` when no key was made.
    pub(super) fn program_key_holds(&self) -> bool {
        let Some((made_from, _)) = self.pr.program_key else {
            return true;
        };
        let own = self.ns.main_module;

        self.src.files[made_from..]
            .iter()
            .all(|file| Some(file.module) != own && self.is_library_file(file.id))
    }

    /// What the program's file `id` shows the others, read from its text once.
    fn program_file_keys(&mut self, id: FileId) -> Option<Arc<FileKeys>> {
        if let Some(known) = self.pr.program_files.get(&id) {
            return known.clone();
        }

        let keys = file_keys(id, &self.src.sources.get(id).text).map(Arc::new);

        self.pr.program_files.insert(id, keys.clone());
        keys
    }
}

/// How a `name :: (` declaration goes on after its parameters.
enum Header {
    /// A procedure with its body from the `{` at this token.
    Body(usize),
    /// A procedure with no body, or a declaration this scan cannot tell.
    Open,
    /// Not a procedure: a parenthesized expression.
    Expression,
}

/// The keys of the file `file` with text `text`, or `None` if it does not lex.
///
/// Two texts that differ only in a procedure body have one interface key and two text keys:
/// `f :: (x: s64) -> s64 { return x + 1; }` and the same with `x + 2`.
pub(in crate::sema) fn file_keys(file: FileId, text: &str) -> Option<FileKeys> {
    let tokens = lex(file, text).ok()?;
    let t: &[Token] = &tokens;

    if t.iter().any(|k| k.span.end as usize > text.len()) {
        return None;
    }

    let mut whole = anywhere(t);
    let meta = t.iter().any(|k| {
        matches!(k.tok, Tok::Directive(name) if matches!(
            name.as_str(),
            "insert"
                | "modify"
                | "code"
                | "dynamic_specialize"
                | "scope_caller"
                | "add_context"
                | "bake_arguments"
                | "bake_constants"
                | "placeholder"
                | "caller_code"
        ))
    });
    let mut executes = false;
    let mut mentioned = Vec::new();
    let mut bodies: Vec<(usize, usize)> = Vec::new();
    let mut declared = Vec::new();

    // What compile-time code names, wherever it is written.
    for (at, k) in t.iter().enumerate() {
        if let Tok::Directive(name) = k.tok
            && matches!(name.as_str(), "run" | "insert" | "assert")
        {
            names_in_directive(t, at, &mut mentioned);
        }
    }

    let mut i = 0;

    while i < t.len() {
        match t[i].tok {
            Tok::Punct(P::ColonColon) => match value_start(t, i + 1) {
                Some((open, Tok::Punct(P::LParen))) => match header(t, open) {
                    Header::Body(open) => {
                        if let Some(Tok::Ident(name)) = i.checked_sub(1).map(|p| t[p].tok) {
                            declared.push(name);
                        }

                        let Some(close) = closing_brace(t, open) else {
                            whole = true;
                            executes = true;

                            break;
                        };

                        bodies.push((open, close));
                        i = close + 1;

                        continue;
                    }
                    Header::Open => {
                        if let Some(Tok::Ident(name)) = i.checked_sub(1).map(|p| t[p].tok) {
                            declared.push(name);
                        }
                    }
                    Header::Expression => whole = true,
                },
                Some((_, Tok::Ident(word)))
                    if matches!(word.as_str(), "struct" | "union" | "enum" | "enum_flags") => {}
                Some((_, Tok::Directive(_))) | None => {}
                Some(_) => whole |= calls_before_semicolon(t, i + 1, &mut mentioned),
            },
            Tok::Directive(name) => match name.as_str() {
                "code" | "location" => whole = true,
                "if" | "ifx" => whole |= calls_before_block(t, i + 1, &mut mentioned),
                _ => {}
            },
            _ => {}
        }

        i += 1;
    }

    // A macro and `#location` give the bodies of other files places in this one.
    let placed = t.iter().any(
        |k| matches!(k.tok, Tok::Directive(name) if matches!(name.as_str(), "expand" | "location")),
    );
    let mut interface = Fingerprint::new("program file interface");

    if placed {
        hash_places(&mut interface, text, t);
    }

    let mut next_body = 0;
    let mut i = 0;

    while i < t.len() {
        if bodies.get(next_body).is_some_and(|b| b.0 == i) {
            if whole {
                hash_tokens(&mut interface, text, &t[i..=bodies[next_body].1]);
            } else {
                std::hash::Hasher::write_u8(&mut interface, 0xff);
            }

            i = bodies[next_body].1 + 1;
            next_body += 1;

            continue;
        }

        hash_tokens(&mut interface, text, &t[i..=i]);
        i += 1;
    }

    mentioned.sort_unstable();
    mentioned.dedup();
    declared.sort_unstable();
    declared.dedup();

    let mut whole_text = Fingerprint::new("program file text");

    std::hash::Hasher::write(&mut whole_text, text.as_bytes());

    Some(FileKeys {
        interface: interface.finish128(),
        text: whole_text.finish128(),
        executes,
        meta,
        declared,
        mentioned,
    })
}

/// Writes the line and column of each token of `text` into `print`.
fn hash_places(print: &mut Fingerprint, text: &str, tokens: &[Token]) {
    let mut at = 0;
    let mut line = 0_u32;
    let mut line_start = 0;

    for token in tokens {
        let start = token.span.start as usize;

        for (n, _) in text.as_bytes()[at..start]
            .iter()
            .enumerate()
            .filter(|&(_, &b)| b == b'\n')
        {
            line += 1;
            line_start = at + n + 1;
        }

        at = start;
        std::hash::Hasher::write_u32(print, line);
        std::hash::Hasher::write_u32(print, (start - line_start) as u32);
    }
}

/// Writes `tokens` of `text` into `print`: their spelling and whether a line ends before each.
fn hash_tokens(print: &mut Fingerprint, text: &str, tokens: &[Token]) {
    for at in tokens {
        if at.tok == Tok::Eof {
            continue;
        }

        std::hash::Hasher::write(
            print,
            &text.as_bytes()[at.span.start as usize..at.span.end as usize],
        );
        std::hash::Hasher::write_u8(print, u8::from(at.newline_before));
    }
}

/// Whether the program runs its own code while it compiles, from what its files show.
pub(in crate::sema) fn runs_own_code<'a>(
    files: impl Iterator<Item = &'a FileKeys> + Clone,
) -> bool {
    if files.clone().any(|f| f.executes) {
        return true;
    }

    let declared: std::collections::BTreeSet<Sym> = files
        .clone()
        .flat_map(|f| f.declared.iter().copied())
        .collect();

    files
        .into_iter()
        .any(|f| f.mentioned.iter().any(|m| declared.contains(m)))
}

/// Whether the file has, wherever it is written (bodies included), a construct that makes the
/// whole file interface.
fn anywhere(t: &[Token]) -> bool {
    t.iter().any(|k| match k.tok {
        Tok::Directive(name) => matches!(
            name.as_str(),
            "run"
                | "insert"
                | "assert"
                | "add_context"
                | "expand"
                | "modify"
                | "bake_arguments"
                | "bake_constants"
        ),
        Tok::Punct(P::Dollar | P::DollarDollar) => true,
        _ => false,
    })
}

/// The names written in the code a `#run`, `#insert` or `#assert` at token `at` holds: its
/// expression, or its block.
fn names_in_directive(t: &[Token], at: usize, into: &mut Vec<Sym>) {
    let mut depth = 0_i32;
    let mut first = true;

    for (n, k) in t.iter().enumerate().skip(at + 1) {
        match k.tok {
            Tok::Punct(P::LBrace | P::DotBrace) => {
                if depth == 0 && !first {
                    return;
                }

                depth += 1;
            }
            Tok::Punct(P::LParen) => {
                depth += 1;
                note_callee(t, n, into);
            }
            Tok::Punct(P::LBracket) => depth += 1,
            Tok::Punct(P::RBrace | P::RParen | P::RBracket) => {
                depth -= 1;

                if depth < 0 {
                    return;
                }
            }
            Tok::Punct(P::Semi) if depth == 0 => return,
            Tok::Eof => return,
            _ => {}
        }

        first = false;
    }
}

/// The first token of the value after a `::` at token `from`, and where it is, looking past the
/// `inline` or `no_inline` a procedure may be declared with.
fn value_start(t: &[Token], from: usize) -> Option<(usize, Tok)> {
    let first = t.get(from)?.tok;

    if let Tok::Ident(word) = first
        && matches!(word.as_str(), "inline" | "no_inline")
        && let Some(next) = t.get(from + 1)
        && next.tok == Tok::Punct(P::LParen)
    {
        return Some((from + 1, next.tok));
    }

    Some((from, first))
}

/// What follows the parameter list that opens at `open`.
fn header(t: &[Token], open: usize) -> Header {
    let mut depth = 0_i32;
    let mut at = open;

    while let Some(k) = t.get(at) {
        match k.tok {
            Tok::Punct(P::LParen) => depth += 1,
            Tok::Punct(P::RParen) => {
                depth -= 1;

                if depth == 0 {
                    break;
                }
            }
            Tok::Eof => return Header::Open,
            _ => {}
        }

        at += 1;
    }

    match t.get(at + 1).map(|k| k.tok) {
        Some(Tok::Punct(P::Arrow | P::LBrace) | Tok::Directive(_)) => {}
        _ => return Header::Expression,
    }

    let mut depth = 0_i32;

    for (n, k) in t.iter().enumerate().skip(at + 1) {
        match k.tok {
            // A named result may have a default value: `-> ok := false, list: [..] s64 = .[]`.
            Tok::Punct(P::LParen | P::LBracket | P::DotBrace | P::DotBracket) => depth += 1,
            Tok::Punct(P::RParen | P::RBracket) => depth -= 1,
            Tok::Punct(P::RBrace) if depth > 0 => depth -= 1,
            Tok::Punct(P::LBrace) if depth == 0 => return Header::Body(n),
            Tok::Punct(P::Semi | P::ColonColon | P::RBrace) if depth == 0 => {
                return Header::Open;
            }
            Tok::Eof => return Header::Open,
            _ => {}
        }
    }

    Header::Open
}

/// The `}` that closes the `{` at `open`.
fn closing_brace(t: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0_i32;

    for (n, k) in t.iter().enumerate().skip(open) {
        match k.tok {
            Tok::Punct(P::LBrace | P::DotBrace) => depth += 1,
            Tok::Punct(P::RBrace) => {
                depth -= 1;

                if depth == 0 {
                    return Some(n);
                }
            }
            _ => {}
        }
    }

    None
}

/// Whether the value of a constant, from token `from` to its `;`, has a call or a parenthesis;
/// the names it calls are added to `called`.
fn calls_before_semicolon(t: &[Token], from: usize, called: &mut Vec<Sym>) -> bool {
    let mut depth = 0_i32;
    let mut any = false;

    for (n, k) in t.iter().enumerate().skip(from) {
        match k.tok {
            Tok::Punct(P::LParen) => {
                any = true;
                note_callee(t, n, called);
            }
            Tok::Punct(P::LBrace | P::DotBrace) => depth += 1,
            Tok::Punct(P::RBrace) => {
                depth -= 1;

                if depth < 0 {
                    return any;
                }
            }
            Tok::Punct(P::Semi) if depth == 0 => return any,
            Tok::Eof => return any,
            _ => {}
        }
    }

    any
}

/// Whether the condition of a `#if` or `#ifx`, from token `from` to its `{` or `;`, has a call
/// or a parenthesis; the names it calls are added to `called`.
fn calls_before_block(t: &[Token], from: usize, called: &mut Vec<Sym>) -> bool {
    let mut any = false;

    for (n, k) in t.iter().enumerate().skip(from) {
        match k.tok {
            Tok::Punct(P::LParen) => {
                any = true;
                note_callee(t, n, called);
            }
            Tok::Punct(P::LBrace | P::Semi) | Tok::Eof => return any,
            _ => {}
        }
    }

    any
}

/// Adds the name just before the parenthesis at `open`, if it is one.
fn note_callee(t: &[Token], open: usize, called: &mut Vec<Sym>) {
    if let Some(Tok::Ident(name)) = open.checked_sub(1).map(|p| t[p].tok) {
        called.push(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(text: &str) -> FileKeys {
        file_keys(FileId(0), text).expect("the text lexes")
    }

    #[test]
    fn a_body_edit_changes_the_text_and_not_the_interface() {
        let a = keys("f :: (x: s64) -> s64 { return x + 1; }\nK :: 3;\n");
        let b = keys("f :: (x: s64) -> s64 { return x + 2; }\nK :: 3;\n");

        assert_eq!(a.interface, b.interface);
        assert_ne!(a.text, b.text);
    }

    #[test]
    fn a_signature_a_constant_and_a_struct_are_interface() {
        let base = keys("f :: (x: s64) -> s64 { return x; }\nK :: 3;\nS :: struct { a: s64; }\n");

        for edited in [
            "f :: (x: s32) -> s64 { return x; }\nK :: 3;\nS :: struct { a: s64; }\n",
            "f :: (x: s64) -> s64 { return x; }\nK :: 4;\nS :: struct { a: s64; }\n",
            "f :: (x: s64) -> s64 { return x; }\nK :: 3;\nS :: struct { a: s32; }\n",
        ] {
            assert_ne!(base.interface, keys(edited).interface, "{edited}");
        }
    }

    #[test]
    fn a_procedure_with_named_results_that_have_defaults_has_its_body_left_out() {
        let a =
            keys("f :: (x: s64) -> ok := false, list: [..] s64 = .[], v: V = .{} { x += 1; }\n");
        let b =
            keys("f :: (x: s64) -> ok := false, list: [..] s64 = .[], v: V = .{} { x += 2; }\n");

        assert_eq!(a.interface, b.interface);
        assert!(a.declared.len() == 1 && a.mentioned.is_empty());
    }

    #[test]
    fn an_inline_procedure_has_its_body_left_out() {
        let a = keys("f :: inline (x: s64) { g(x); }\n");
        let b = keys("f :: inline (x: s64) { h(x); }\n");

        assert_eq!(a.interface, b.interface);
        assert!(a.mentioned.is_empty());
    }

    #[test]
    fn comments_and_spacing_are_not_interface() {
        let a = keys("f :: (x: s64) -> s64 { return x; }\n");
        let b = keys("// note\nf :: (x: s64) -> s64 {\n    return x;\n}\n");

        assert_eq!(a.interface, b.interface);
    }

    #[test]
    fn a_procedure_inside_a_struct_has_its_body_left_out() {
        let a = keys("S :: struct { go :: (s: *S) { s.n += 1; } n: s64; }\n");
        let b = keys("S :: struct { go :: (s: *S) { s.n += 2; } n: s64; }\n");

        assert_eq!(a.interface, b.interface);
    }

    #[test]
    fn a_file_with_a_construct_that_reaches_other_files_takes_its_whole_text() {
        for construct in [
            "twice :: (x: s64) -> s64 #expand { return x * 2; }",
            "same :: (x: $T) -> T { return x; }",
            "LIMIT :: #run 3 + 4;",
            "Pair :: Table(s64, s64);",
            "#insert \"EXTRA :: 5;\";",
            "#add_context mark: s64;",
        ] {
            let a = keys(&format!("{construct}\nf :: () -> s64 {{ return 1; }}\n"));
            let b = keys(&format!("{construct}\nf :: () -> s64 {{ return 2; }}\n"));

            assert_ne!(a.interface, b.interface, "{construct}");
        }
    }

    #[test]
    fn a_program_runs_its_own_code_when_it_says_so_or_names_a_procedure_it_declares() {
        let runs = |texts: &[&str]| {
            let all: Vec<FileKeys> = texts.iter().map(|t| keys(t)).collect();

            runs_own_code(all.iter())
        };

        assert!(runs(&[
            "K :: #run two();",
            "two :: () -> s64 { return 2; }"
        ]));
        assert!(runs(&[
            "f :: () { #assert two() == 2; }",
            "two :: () -> s64 { return 2; }"
        ]));
        assert!(runs(&["K :: two();", "two :: () -> s64 { return 2; }"]));
        assert!(!runs(&[
            "K :: #run 1 + 1;",
            "two :: () -> s64 { return 2; }"
        ]));
        assert!(!runs(&["f :: () { #insert \"x := 1;\"; }"]));
        assert!(!runs(&[
            "Pair :: Table(s64, s64);",
            "f :: (x: s64) -> s64 { return x; }"
        ]));
        assert!(!runs(&[
            "f :: (x: s64) -> s64 { return g(x); }",
            "g :: (x: s64) -> s64 { return x; }"
        ]));
    }

    #[test]
    fn a_file_that_makes_declarations_while_a_body_is_checked_is_meta() {
        assert!(keys("f :: () { #insert \"x :: 1;\"; }").meta);
        assert!(keys("f :: (x: Code) #modify { return true; } {}").meta);
        assert!(!keys("f :: (x: s64) -> s64 { return x; }").meta);
    }
}
