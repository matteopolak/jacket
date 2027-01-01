//! What a library file declares and does when it is loaded, read off its text without making
//! tokens or a tree.
//!
//! A compile loads a module of the library only when a name needs it or when loading it does
//! something by itself. An [`Outline`] answers both from the text, for a fraction of what a parse
//! costs. It follows the statements at file level by their brackets, strings and comments, so how a
//! file is laid out does not matter.
//!
//! Loading a file evaluates some of it: the conditions of its `#if`s, what it opens with `using`,
//! and the values of its parameters and imports. That may run code, so a module is only quiet when
//! all of it is inert: literals, operators, casts, enums of those, and constants of the module that
//! are inert too ([`reads_are_inert`] asks its other files). An `#assert` is quiet when the target
//! or a parameter at its default makes it true, or when it is a check of a layout, which waits for
//! a use of its type.
//!
//! It errs on one side: it may hold a name the file does not declare (one in a branch of an `#if`
//! this cannot decide), or say that the file acts when it does not, which only loads a module
//! nothing needed. It never misses a name or an effect; where the text is not one it can follow, it
//! says that the file acts. `outlines_miss_nothing` compares it with the parse of every library
//! file, as it is and laid out in other ways.
use std::hash::Hasher;
use std::ops::Range;

use super::marks::{Mark, Marks};
use super::{
    Hit, NESTED_STOPS, Scan, VALUE_STOPS, blank, block_comment_end, ends_number, here_string_end,
    line_end, note, string_end, word_end,
};
use crate::fxhash::FxHasher;
use crate::lexer::api::PlatformTarget;
use crate::lexer::punct::P;
use crate::lexer::scan::{is_ident_char, is_ident_start};

/// Notes on a declaration that make it part of the program though nothing names it.
const PLACING_NOTES: [&[u8]; 3] = [b"Section", b"Module_Asm", b"Interrupt"];

/// What makes a library part of the program though nothing calls it.
const LINK_ALWAYS: &[u8] = b"link_always";

/// Names that stand for themselves in what is evaluated: none of them can be declared.
const PREDECLARED: [&[u8]; 21] = [
    b"true", b"false", b"null", b"OS", b"CPU", b"bool", b"int", b"float", b"float32", b"float64",
    b"u8", b"u16", b"u32", b"u64", b"s8", b"s16", b"s32", b"s64", b"string", b"void", b"xx",
];

/// Words that a `(` may follow in what is evaluated without it being a call.
const NOT_CALLEES: [&[u8]; 5] = [b"size_of", b"align_of", b"ifx", b"then", b"else"];

/// What a check of a layout measures with.
const MEASURES: [&[u8]; 3] = [b"size_of", b"align_of", b"offset_of"];

/// A constant every file sees, which `Runtime_Support` declares from the target alone.
const GLOBAL_CONSTANT: &[u8] = b"OS_IS_UNIX";

/// Where an `#import` finds its module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImportKind {
    /// `#import "Name"`: on the import path.
    Module,
    /// `#import,file "path"`
    File,
    /// `#import,dir "path"`
    Dir,
}

/// An `#import` at file level. One in a body is loaded with the body.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OutlineImport {
    pub kind: ImportKind,
    pub path: Box<str>,
    /// Whether it passes arguments, which make an instance of the module of their own.
    pub arguments: bool,
    /// Whether the names of the module become names of the file (`using #import`).
    pub reexported: bool,
}

/// What loading a file would lead to. See the module's documentation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outline {
    pub imports: Vec<OutlineImport>,
    /// The paths of the `#load`s, relative to the file.
    pub loads: Vec<Box<str>>,
    /// Loading the file does more than declare names: it adds to the context, runs code, exports a
    /// symbol, refuses the target, or is not text the outline can follow. Nothing else is worked out
    /// then.
    pub acts: bool,
    /// What loading the file asks of names it does not declare: the module does more than declare
    /// names unless [`reads_are_inert`] in its files.
    pub reads: Vec<Read>,
    /// An `#assert` of the file holds by the value of a name, which may be a parameter: an
    /// instance with arguments has to be loaded to check it.
    pub asserts_names: bool,
    /// It checks a layout. Such a check waits for a use of its type, unless typed code can be
    /// exported, which runs them all.
    pub checks_layouts: bool,
}

/// A name that loading a file evaluates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Read {
    pub name: Box<str>,
    /// The value an `#assert` needs the name to be written as.
    pub wanted: Option<bool>,
}

/// The names a file may declare at file level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// The hashes of the names, sorted.
    names: Vec<u64>,
    /// The file may declare names that its text does not tell (the members of a `using`).
    pub open: bool,
}

impl Outline {
    /// The outline of `text`, a file of the library read for `target`, and the names in it.
    #[must_use]
    pub fn of(text: &[u8], target: PlatformTarget) -> (Self, Names) {
        Reader::new(text, target).read()
    }
}

impl Names {
    /// Whether the file itself may declare the name whose [`name_key`] is `key`; what it
    /// re-exports is not asked.
    #[must_use]
    pub fn may_declare(&self, key: u64) -> bool {
        self.open || self.names.binary_search(&key).is_ok()
    }
}

/// What [`Names::may_declare`] asks a name by.
#[must_use]
pub fn name_key(name: &str) -> u64 {
    key(name.as_bytes())
}

fn key(name: &[u8]) -> u64 {
    let mut hasher = FxHasher::default();

    hasher.write(name);
    hasher.finish()
}

/// A name to resolve, with the value an `#assert` needs it to be written as.
type Wanted<'a> = (&'a [u8], Option<bool>);

/// Resolves the names that loading evaluates against the constants `files` declare. Returns those
/// none declares, or `None` when one is not inert or not what is wanted.
fn resolve<'a>(files: &[Reader<'a>], mut names: Vec<Wanted<'a>>) -> Option<Vec<Wanted<'a>>> {
    let mut seen: Vec<Wanted<'_>> = Vec::new();
    let mut undeclared = Vec::new();

    while let Some((name, wanted)) = names.pop() {
        if seen.contains(&(name, wanted)) {
            continue;
        }

        seen.push((name, wanted));
        let mut declared = false;

        for file in files {
            for (_, value) in file.constants.iter().filter(|(it, _)| *it == name) {
                let mut read = Vec::new();

                declared = true;
                file.inert(value.clone(), &mut read)?;
                names.extend(read.into_iter().map(|name| (name, None)));

                if let Some(wanted) = wanted {
                    let text = file.src[value.clone()].trim_ascii();
                    let text = text.strip_suffix(b";").unwrap_or(text).trim_ascii_end();
                    let wanted: &[u8] = if wanted {
                        b"true"
                    } else {
                        b"false"
                    };

                    (text == wanted).then_some(())?;
                }
            }
        }

        if !declared {
            undeclared.push((name, wanted));
        }
    }

    Some(undeclared)
}

/// Whether what a module made of `files` asks of names that the file asking does not declare
/// ([`Outline::reads`]) is answered by its constants without running anything.
#[must_use]
pub fn reads_are_inert(files: &[&[u8]], target: PlatformTarget, reads: &[Read]) -> bool {
    let mut readers: Vec<Reader<'_>> = files.iter().map(|text| Reader::new(text, target)).collect();

    for reader in &mut readers {
        // A file that cannot be followed says so in its own outline.
        let _ = reader.file();
    }

    let names = reads
        .iter()
        .map(|read| (read.name.as_bytes(), read.wanted))
        .collect();

    resolve(&readers, names).is_some_and(|undeclared| {
        undeclared
            .iter()
            .all(|&(name, wanted)| name == GLOBAL_CONSTANT && wanted.is_none())
    })
}

/// Where to read on, or `None` when the text is not one this can follow.
type Step = Option<usize>;

struct Reader<'a> {
    src: &'a [u8],
    marks: Marks,
    target: PlatformTarget,
    outline: Outline,
    names: Names,
    /// The constants and parameters of the file, and where the value of each is.
    constants: Vec<(&'a [u8], Range<usize>)>,
    /// What loading the file evaluates.
    evaluated: Vec<Range<usize>>,
    /// The names it evaluates that are not in one of those places.
    read: Vec<&'a [u8]>,
    /// The names an `#assert` holds by, and the value it needs each to have.
    asserted: Vec<(&'a [u8], bool)>,
}

impl<'a> Reader<'a> {
    fn new(src: &'a [u8], target: PlatformTarget) -> Self {
        Self {
            src,
            marks: Marks::of(src),
            target,
            outline: Outline::default(),
            names: Names::default(),
            constants: Vec::new(),
            evaluated: Vec::new(),
            read: Vec::new(),
            asserted: Vec::new(),
        }
    }

    fn read(mut self) -> (Outline, Names) {
        if self.file().is_none() || self.outline.acts || self.reads_inertly().is_none() {
            let outline = Outline {
                acts: true,
                ..Outline::default()
            };
            let names = Names {
                open: true,
                ..Names::default()
            };

            return (outline, names);
        }

        self.names.names.sort_unstable();
        (self.outline, self.names)
    }

    /// Whether all that loading the file evaluates of what it declares is inert, and what its
    /// asserts need of that holds. The other names are left in the outline.
    fn reads_inertly(&mut self) -> Option<()> {
        let mut names: Vec<_> = self.read.iter().map(|&name| (name, None)).collect();
        let mut inert = Vec::new();

        for text in &self.evaluated {
            self.inert(text.clone(), &mut inert)?;
        }

        names.extend(inert.into_iter().map(|name| (name, None)));
        names.extend(
            self.asserted
                .iter()
                .map(|&(name, wanted)| (name, Some(wanted))),
        );

        let mut undeclared = resolve(std::slice::from_ref(self), names)?;

        undeclared.sort_unstable();

        for (name, wanted) in undeclared {
            let name = std::str::from_utf8(name).ok()?;

            self.outline.reads.push(Read {
                name: name.into(),
                wanted,
            });
        }

        Some(())
    }

    /// Reads the statements of the file.
    fn file(&mut self) -> Option<()> {
        let src = self.src;
        let mut at = if src.starts_with(&[0xEF, 0xBB, 0xBF]) {
            3
        } else {
            0
        };

        if src[at..].starts_with(b"#!") {
            at = line_end(src, at);
        }

        // For each block of an `#if` being read, whether its condition is known to hold.
        let mut blocks: Vec<bool> = Vec::new();

        while !self.outline.acts {
            at = self.next(at);

            if at >= src.len() {
                return blocks.is_empty().then_some(());
            }

            at = self.step(at, &mut blocks)?;
        }

        Some(())
    }

    /// The statement at `at`, or the brace around some.
    fn step(&mut self, at: usize, blocks: &mut Vec<bool>) -> Step {
        match self.src.get(at)? {
            b';' => Some(at + 1),
            b'}' if blocks.pop()? => self.skip_else(at + 1),
            b'}' => Some(at + 1),
            // The block of an `else`.
            b'{' => {
                blocks.push(false);
                Some(at + 1)
            }
            b'@' => self.note(at),
            b'#' => self.directive(at, blocks),
            &b if is_ident_start(b) => self.declaration(at),
            _ => None,
        }
    }

    /// The statement or the block at `at`, which the target leaves out: past it, with nothing noted.
    fn left_out(&mut self, at: usize) -> Step {
        let at = self.next(at);

        if self.src.get(at) == Some(&b'{') {
            return self.block_end(at);
        }

        let noted = (
            std::mem::take(&mut self.outline),
            std::mem::take(&mut self.names),
        );
        let (constants, evaluated, read, asserted) = (
            self.constants.len(),
            self.evaluated.len(),
            self.read.len(),
            self.asserted.len(),
        );
        let end = match self.directive_word(at) {
            Some((b"if", end)) => match self.guarded(end)? {
                Guarded::Block(at) | Guarded::Statement(at) => self.left_out(at),
            },
            _ => self.step(at, &mut Vec::new()),
        };

        (self.outline, self.names) = noted;
        self.constants.truncate(constants);
        self.evaluated.truncate(evaluated);
        self.read.truncate(read);
        self.asserted.truncate(asserted);
        end
    }

    /// The word at `at`, and where it ends.
    fn word(&self, at: usize) -> Option<(&'a [u8], usize)> {
        let src = self.src;

        if !src.get(at).copied().is_some_and(is_ident_start) {
            return None;
        }

        let end = word_end(src, at);

        // `a\ b` is one name written in two parts, which the lexer joins.
        (src.get(end) != Some(&b'\\')).then_some((&src[at..end], end))
    }

    /// The word of the directive whose `#` is at `at`, and where it ends.
    fn directive_word(&self, at: usize) -> Option<(&'a [u8], usize)> {
        (self.src.get(at) == Some(&b'#')).then_some(())?;
        self.word(self.next(at + 1))
    }

    /// The next byte that is no blank or comment, from `at` on.
    #[inline]
    fn next(&self, mut at: usize) -> usize {
        loop {
            match self.src.get(at) {
                Some(&b) if blank(b) => at += 1,
                Some(0xc2) if self.src.get(at + 1) == Some(&0xa0) => at += 2,
                Some(b'/') => match self.comment(at) {
                    Some(end) if end > at + 1 => at = end,
                    _ => return at,
                },
                _ => return at,
            }
        }
    }

    /// Just past the comment that starts at the `/` at `at`, or past the `/` when none does.
    fn comment(&self, at: usize) -> Step {
        match self.src.get(at + 1) {
            Some(b'/') => Some(self.marks.next(Mark::Newline, at).unwrap_or(self.src.len())),
            Some(b'*') => block_comment_end(self.src, at),
            _ => Some(at + 1),
        }
    }

    /// Just past what is written at `at`, a mark that is no bracket: a string, a comment, a note, a
    /// directive with the text of a here-string, or the mark alone.
    fn past(&self, at: usize) -> Step {
        match self.src[at] {
            b'"' => self.string_end(at + 1),
            b'/' => self.comment(at),
            b'@' => note(self.src, at),
            b'#' => match self.directive_word(at) {
                Some((b"string", end)) => here_string_end(self.src, end),
                Some((_, end)) => Some(end),
                None => Some(at + 1),
            },
            _ => Some(at + 1),
        }
    }

    /// Just past the quote that closes the string whose text starts at `at`.
    fn string_end(&self, mut at: usize) -> Step {
        loop {
            let mark = self.marks.next(Mark::Body, at)?;

            match self.src[mark] {
                b'"' => return Some(mark + 1),
                b'\\' => at = mark + 2,
                _ => at = mark + 1,
            }
        }
    }

    /// Just past the `}` that closes the `{` at `open`.
    fn block_end(&self, open: usize) -> Step {
        let mut at = open + 1;
        let mut depth = 1usize;

        while depth > 0 {
            let mark = self.marks.next(Mark::Body, at)?;

            at = match self.src[mark] {
                b'{' => {
                    depth += 1;
                    self.opened(mark)?
                }
                b'}' => {
                    depth -= 1;
                    mark + 1
                }
                _ => self.past(mark)?,
            };
        }

        Some(at)
    }

    /// Just past the `{` or `[` at `at`. `1.{` is the number `1.` and a brace, which only the lexer
    /// tells from `x.{`.
    fn opened(&self, at: usize) -> Step {
        let before = &self.src[..at];

        (!before.ends_with(b".") || !ends_number(&before[..at - 1])).then_some(at + 1)
    }

    fn name(&mut self, name: &[u8]) {
        self.names.names.push(key(name));
    }

    /// The note at `at`.
    fn note(&mut self, at: usize) -> Step {
        let end = note(self.src, at)?;

        self.outline.acts |= PLACING_NOTES
            .iter()
            .any(|name| self.src[at + 1..end].starts_with(name));
        Some(end)
    }

    /// A statement that starts with a word: a declaration, `using`, or the `else` of an `#if`.
    fn declaration(&mut self, at: usize) -> Step {
        let (word, end) = self.word(at)?;

        match word {
            b"else" => return Some(end),
            // An arm of a `#if x == {`: its value names nothing here.
            b"case" => {
                let next = self.statement(end, false)?;

                self.evaluated.push(end..next);

                return Some(next);
            }
            b"using" => return self.using(end),
            b"operator" => {
                let colon = end + self.src[end..].iter().position(|&b| b == b':')?;
                let mut name = word.to_vec();

                name.extend(
                    self.src[end..colon]
                        .iter()
                        .filter(|b| !b.is_ascii_whitespace()),
                );

                // `operator /* why */ + ::`
                if name.windows(2).any(|pair| matches!(pair, b"/*" | b"//")) {
                    return None;
                }

                self.name(&name);

                return self.statement(colon, false);
            }
            _ => {}
        }

        self.name(word);
        let mut at = self.next(end);

        while self.src.get(at) == Some(&b',') {
            at = self.next(at + 1);

            // `a, using b := f();`
            let (word, end) = self.word(at)?;

            self.outline.acts |= word == b"using";
            self.name(word);
            at = self.next(end);
        }

        (self.src.get(at) == Some(&b':')).then_some(())?;
        let next = self.statement(at, false)?;
        let second = self.next(at + 1);

        if self.src.get(second) == Some(&b':') {
            self.constants.push((word, second + 1..next));
        }

        Some(next)
    }

    /// `using` at file level, from just after the word. What is opened is evaluated, unless it is
    /// a module or an enum written out here.
    fn using(&mut self, at: usize) -> Step {
        let src = self.src;
        let mut at = self.next(at);

        // `using,only(a, b)`
        while src.get(at) == Some(&b',') {
            let (filter, end) = self.word(self.next(at + 1))?;

            // `using,map(rename)`: any name may come out of the mapper, which runs.
            self.outline.acts |= !matches!(filter, b"only" | b"except");
            at = self.next(end);

            if src.get(at) == Some(&b'(') {
                at = self.next(self.brackets(at)?);
            }
        }

        // `using #import "Y";`
        if self.imports_at(at) {
            return self.statement(at, true);
        }

        let (word, end) = self.word(at)?;
        let colon = self.next(end);

        self.name(word);

        // `using N;`
        if src.get(colon) == Some(&b';') {
            self.read.push(word);
            self.names.open = true;

            return Some(colon + 1);
        }

        let second = (src.get(colon) == Some(&b':')).then(|| self.next(colon + 1));
        let Some(value) = second
            .filter(|&at| src.get(at) == Some(&b':'))
            .map(|at| self.next(at + 1))
        else {
            // `using x: T;` and the like: a variable, whose type is evaluated.
            self.outline.acts = true;
            return self.statement(colon, false);
        };

        // `using X :: #import "Y";`
        if self.imports_at(value) {
            return self.statement(value, true);
        }

        self.names.open = true;

        match self.word(value) {
            Some((b"enum" | b"enum_flags", end)) => {
                let mut read = std::mem::take(&mut self.read);

                self.enum_values(end, &mut read)?;
                self.read = read;
            }
            _ => self.outline.acts = true,
        }

        self.statement(value, false)
    }

    fn imports_at(&self, at: usize) -> bool {
        self.directive_word(at)
            .is_some_and(|(word, _)| word == b"import")
    }

    /// Adds the names that the values of an enum read, apart from its own members, from just after
    /// `enum`.
    fn enum_values(&self, at: usize, names: &mut Vec<&'a [u8]>) -> Option<()> {
        let open = self.marks.next(Mark::Body, at)?;
        let open = match self.src[open] {
            b'{' => open,
            // `enum u32 #specified {`
            b'#' => self.marks.next(Mark::Body, open + 1)?,
            _ => return None,
        };

        (self.src[open] == b'{').then_some(())?;

        let close = self.block_end(open)? - 1;
        let mut used = Vec::new();
        let mut members = Vec::new();
        let mut at = open + 1;

        // A member starts each part of the braces.
        while at < close {
            at = self.next(at);

            if let Some((member, _)) = self.word(at) {
                members.push(member);
            }

            let end = self.src[at..close]
                .iter()
                .position(|&b| b == b';')
                .map_or(close, |end| at + end);

            self.inert(at..end, &mut used)?;
            at = end + 1;
        }

        members.sort_unstable();
        used.retain(|name| members.binary_search(name).is_err());
        names.append(&mut used);
        Some(())
    }

    /// Adds the names that evaluating `text` reads to `names`, or `None` when it may do more than
    /// read them: when it holds a call, a block or a directive.
    fn inert(&self, text: Range<usize>, names: &mut Vec<&'a [u8]>) -> Option<()> {
        let src = self.src;
        let mut at = text.start;
        // Whether a `(` here would call what is before it, and whether a `.` is before.
        let (mut callable, mut member) = (false, false);

        loop {
            at = self.next(at);

            if at >= text.end {
                return Some(());
            }

            let b = src[at];

            if is_ident_start(b) {
                let (word, end) = self.word(at)?;

                at = end;

                // The value of a constant that is an enum.
                if matches!(word, b"enum" | b"enum_flags") {
                    return self.enum_values(at, names);
                }

                if word == b"cast" {
                    // `cast(u32) x`, `cast,no_check (u32) x`
                    let open = at + src[at..text.end].iter().position(|&b| b == b'(')?;

                    at = self.brackets(open)?;
                    (!src[open..at].contains(&b'#')).then_some(())?;
                    (callable, member) = (false, false);

                    continue;
                }

                let keyword = NOT_CALLEES.contains(&word);

                if !member && !keyword && !PREDECLARED.contains(&word) {
                    names.push(word);
                }

                (callable, member) = (!keyword, false);

                continue;
            }

            if b.is_ascii_digit() {
                at = word_end(src, at);
                (callable, member) = (true, false);

                continue;
            }

            match b {
                b'"' => at = self.string_end(at + 1)?,
                // The value of a constant that is an import: loading it is judged by itself.
                b'#' if self.imports_at(at) => return Some(()),
                // `#exists(x)` only looks the name up.
                b'#' => {
                    let (word, end) = self.directive_word(at)?;

                    (word == b"exists").then_some(())?;
                    at = self.brackets(self.next(end))?;
                }
                b'@' => return None,
                b'(' if callable => return None,
                b'{' if !member => return None,
                _ => at += 1,
            }

            callable = matches!(b, b')' | b']' | b'}' | b'"');
            member = b == b'.';
        }
    }

    /// The values in the list of parameters or arguments between the brackets at `open` and before
    /// `end`, which are evaluated. A parameter that `declares` names one is a constant of the file.
    fn values(&mut self, open: usize, end: usize, declares: bool) -> Option<()> {
        let src = self.src;
        let close = end - 1;
        let mut at = open + 1;
        let mut start = at;
        let mut value = None;
        let mut depth = 0usize;
        let mut parameter: Option<usize> = None;

        loop {
            at = self.next(at);

            if at >= close || depth == 0 && src[at] == b',' {
                // An argument with no name is all value.
                if let Some(value) = value.or((!declares).then_some(start)) {
                    self.evaluated.push(value..at.min(close));

                    if let Some(parameter) = parameter {
                        self.constants[parameter].1 = value..at.min(close);
                    }
                }

                if at >= close {
                    return Some(());
                }

                at += 1;
                (start, value, parameter) = (at, None, None);

                continue;
            }

            if declares
                && value.is_none()
                && depth == 0
                && let Some((name, after)) = self.word(at)
            {
                if src.get(self.next(after)) == Some(&b':') {
                    self.constants.push((name, 0..0));
                    parameter = Some(self.constants.len() - 1);
                }

                at = after;

                continue;
            }

            match src[at] {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth = depth.checked_sub(1)?,
                b'"' => {
                    at = self.string_end(at + 1)?;
                    continue;
                }
                b'=' if depth == 0 && value.is_none() => value = Some(at + 1),
                _ => {}
            }

            at += 1;
        }
    }

    /// The rest of a statement, from `at` on, for the directives and notes in it. Returns where the
    /// next one may start: past the `;` or past the body that ends it, or at a `}` around it.
    /// `reexported` is whether the module of an `#import` in it is made part of this one.
    fn statement(&mut self, mut at: usize, reexported: bool) -> Step {
        let src = self.src;
        let mut depth = 0usize;

        loop {
            let Some(mark) = self.marks.next(Mark::Statement, at) else {
                return (depth == 0).then_some(src.len());
            };

            at = match src[mark] {
                b'{' => {
                    let end = self.block_end(mark)?;

                    self.opened(mark)?;

                    // The body of a procedure or a struct, but not `.{ }`.
                    if depth == 0 && !src[..mark].ends_with(b".") && self.ends_statement(end) {
                        return Some(end);
                    }

                    end
                }
                b'(' => {
                    depth += 1;
                    mark + 1
                }
                b'[' => {
                    depth += 1;
                    self.opened(mark)?
                }
                b'}' if depth == 0 => return Some(mark),
                b';' if depth == 0 => return Some(mark + 1),
                b')' | b']' | b'}' => {
                    depth = depth.checked_sub(1)?;
                    mark + 1
                }
                b'@' => self.note(mark)?,
                b'#' => match self.directive_word(mark) {
                    None => mark + 1,
                    Some((b"import", end)) => self.import(end, reexported)?,
                    Some((b"string", end)) => {
                        let end = here_string_end(src, end)?;

                        // `USAGE :: #string END`, with no `;` after it.
                        if depth == 0 && self.ends_statement(end) {
                            return Some(end);
                        }

                        end
                    }
                    Some((b"library" | b"system_library" | b"foreign_library", end)) => {
                        self.library(end)?;
                        end
                    }
                    Some((word, end)) => {
                        // `f :: () #program_export {`
                        self.outline.acts |= word == b"program_export";
                        end
                    }
                },
                _ => self.past(mark)?,
            };
        }
    }

    /// Whether the statement whose braces or here-string end just before `at` ends there: what comes next can start
    /// another one, or ends the file or the block around it. A `;` or a note after it is read with
    /// what follows.
    fn ends_statement(&self, at: usize) -> bool {
        let next = self.next(at);

        match self.src.get(next) {
            None | Some(b'}' | b';' | b'@') => true,
            // The body after a `#modify {}`, and that `#modify`, are of the same statement.
            Some(b'#') => self
                .directive_word(next)
                .is_some_and(|(word, _)| word != b"modify"),
            Some(&b) => is_ident_start(b),
        }
    }

    /// The flags of the `#library` whose word ends at `at`.
    fn library(&mut self, at: usize) -> Option<()> {
        let mut end = self.next(at);

        while self.src.get(end) == Some(&b',') {
            let (flag, after) = self.word(self.next(end + 1))?;

            self.outline.acts |= flag == LINK_ALWAYS;
            end = self.next(after);
        }

        Some(())
    }

    /// Notes the `#import` whose word ends at `at`. Returns the end of its path.
    fn import(&mut self, at: usize, reexported: bool) -> Step {
        let mut kind = ImportKind::Module;
        let mut at = self.next(at);

        if self.src.get(at) == Some(&b',') {
            let (word, end) = self.word(self.next(at + 1))?;

            kind = match word {
                b"file" => ImportKind::File,
                b"dir" => ImportKind::Dir,
                _ => return None,
            };
            at = self.next(end);
        }

        let (path, end) = self.string(at)?;
        let open = self.next(end);
        let arguments = self.src.get(open) == Some(&b'(');

        if arguments {
            let close = self.brackets(open)?;

            self.values(open, close, false)?;
        }

        self.outline.imports.push(OutlineImport {
            kind,
            path,
            arguments,
            reexported,
        });
        Some(end)
    }

    /// The string literal at `at`, and where it ends.
    fn string(&self, at: usize) -> Option<(Box<str>, usize)> {
        (self.src.get(at) == Some(&b'"')).then_some(())?;
        let end = string_end(self.src, at + 1)?;
        let text = std::str::from_utf8(&self.src[at + 1..end - 1]).ok()?;

        (!text.contains('\\')).then_some((text.into(), end))
    }

    /// Just past the bracket that closes the one at `at`.
    fn brackets(&self, at: usize) -> Step {
        let mut scan = Scan::new(self.src, at + 1);
        let mut depth = 0usize;

        loop {
            match scan.next(&NESTED_STOPS)? {
                Hit::End => return None,
                Hit::Punct {
                    p,
                    at,
                    ..
                } => match p {
                    P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket => depth += 1,
                    P::RParen | P::RBracket | P::RBrace if depth == 0 => return Some(at + 1),
                    P::RParen | P::RBracket | P::RBrace => depth -= 1,
                    _ => {}
                },
                Hit::HereString | Hit::Note | Hit::Directive(_) => {}
            }
        }
    }

    /// The directive at `at`, which starts a statement.
    fn directive(&mut self, at: usize, blocks: &mut Vec<bool>) -> Step {
        let (word, end) = self.directive_word(at)?;

        match word {
            b"scope_file" | b"scope_module" | b"scope_export" | b"no_reset" => Some(end),
            b"if" => self.static_if(end, blocks),
            b"import" | b"library" | b"system_library" | b"foreign_library" => {
                self.statement(at, false)
            }
            b"load" => {
                let (path, end) = self.string(self.next(end))?;

                self.outline.loads.push(path);
                Some(end)
            }
            b"assert" => {
                // A check of a layout waits for a use of the type it measures. Any other has to
                // be true here: `#assert OS == .WINDOWS;` is what a module of another system says
                // when it is loaded, and a condition may run code.
                if let Some(read) = self.layout_check_end(end) {
                    self.outline.checks_layouts = true;

                    // Nothing else of such a check is a directive or a note.
                    let next = self.next(read);

                    if self.src.get(next) == Some(&b';') {
                        return Some(next + 1);
                    }
                } else {
                    let mut after = end;

                    if self.fold_or(&mut after) != Some(true) || !self.ends_condition(after) {
                        match self.asserted_name(end) {
                            Some(asserted) => {
                                self.outline.asserts_names = true;
                                self.asserted.push(asserted);
                            }
                            None => self.outline.acts = true,
                        }
                    }
                }

                self.statement(end, false)
            }
            b"module_parameters" => {
                let mut at = self.next(end);

                while self.src.get(at) == Some(&b'(') {
                    let end = self.brackets(at)?;

                    self.words(at, end)?;
                    self.values(at, end, true)?;
                    at = self.next(end);
                }

                // The names in the block after the parameters are declared in the module too.
                Some(at)
            }
            // `#add_context`, `#run`, `#insert`, and what this does not know.
            _ => None,
        }
    }

    /// Whether the condition of an `#assert` ends before `at`: its message or the `;` is next.
    fn ends_condition(&self, at: usize) -> bool {
        matches!(self.src.get(self.next(at)), Some(b';' | b',' | b'"'))
    }

    /// The name and the value it needs, when the condition from `at` on is `NAME` or `!NAME`.
    fn asserted_name(&self, at: usize) -> Option<(&'a [u8], bool)> {
        let mut at = self.next(at);
        let mut wanted = true;

        if self.src.get(at) == Some(&b'!') {
            (at, wanted) = (self.next(at + 1), false);
        }

        let (name, end) = self.word(at)?;

        self.ends_condition(end).then_some((name, wanted))
    }

    /// Where the condition from `at` on ends, when it is a check of a layout, which sema parks until the type
    /// is used (`Compiler::parks_layout_assert`): `size_of(T) == 8`, `align_of(T.a) == 8` or
    /// `offset_of(T, "a") == 0`, in parentheses or not.
    fn layout_check_end(&self, at: usize) -> Step {
        let src = self.src;
        let eat = |at: usize, what: &[u8]| {
            let at = self.next(at);

            src.get(at..)
                .is_some_and(|rest| rest.starts_with(what))
                .then_some(at + what.len())
        };
        let check = || {
            let (at, parenthesized) = eat(at, b"(").map_or((at, false), |at| (at, true));
            let (function, at) = self.word(self.next(at))?;

            MEASURES.contains(&function).then_some(())?;
            let (_, mut at) = self.word(self.next(eat(at, b"(")?))?;

            if let Some(member) = eat(at, b".") {
                at = self.word(self.next(member))?.1;
            }

            if let Some(comma) = eat(at, b",") {
                let quote = self.next(comma);

                (src.get(quote) == Some(&b'"')).then_some(())?;
                at = self.string_end(quote + 1)?;
            }

            let number = self.next(eat(eat(at, b")")?, b"==")?);

            src.get(number)?.is_ascii_digit().then_some(())?;

            let mut at = word_end(src, number);

            if parenthesized {
                // `#assert(size_of(T) == 8, "why")`
                if let Some(message) = eat(at, b",") {
                    return Some(message);
                }

                at = eat(at, b")")?;
            }

            self.ends_condition(at).then_some(at)
        };

        check()
    }

    /// `#if` at file level, from just after the word.
    fn static_if(&mut self, at: usize, blocks: &mut Vec<bool>) -> Step {
        match self.condition(at)? {
            (Guarded::Block(at) | Guarded::Statement(at), Some(false)) => self.left_out(at),
            (Guarded::Block(open), holds) => {
                blocks.push(holds == Some(true));
                Some(open + 1)
            }
            (Guarded::Statement(at), Some(true)) => {
                let end = self.step(at, blocks)?;

                self.skip_else(end)
            }
            (Guarded::Statement(at), None) => Some(at),
        }
    }

    /// From just after what an `#if` whose condition holds guards, past the `else` arms, which do
    /// not apply.
    fn skip_else(&mut self, mut at: usize) -> Step {
        while let Some((b"else", arm)) = self.word(self.next(at)) {
            at = self.left_out(arm)?;
        }

        Some(at)
    }

    /// What the condition from `at` on guards, and whether it holds when the target decides that.
    fn condition(&mut self, at: usize) -> Option<(Guarded, Option<bool>)> {
        let mut end = at;

        if let Some(holds) = self.fold_or(&mut end) {
            let next = self.next(end);

            if self.src.get(next) == Some(&b'{') {
                return Some((Guarded::Block(next), Some(holds)));
            }

            if self.starts_statement(next) {
                return Some((Guarded::Statement(next), Some(holds)));
            }
        }

        let guarded = self.guarded(at)?;
        let (Guarded::Block(end) | Guarded::Statement(end)) = guarded;

        self.evaluated.push(at..self.condition_end(at, end));
        Some((guarded, None))
    }

    /// Where the condition from `from` ends, when what it guards is read to `end`: before the
    /// names of a declaration right after it.
    fn condition_end(&self, from: usize, end: usize) -> usize {
        let Some(colon) = self.src[from..end].iter().position(|&b| b == b':') else {
            return end;
        };
        let mut text = self.src[from..from + colon].trim_ascii_end();

        loop {
            let name = text
                .iter()
                .rposition(|&b| !is_ident_char(b))
                .map_or(0, |at| at + 1);
            let before = text[..name].trim_ascii_end();

            // `a, b: int`
            match before.strip_suffix(b",") {
                Some(rest) => text = rest.trim_ascii_end(),
                None => return from + name,
            }
        }
    }

    /// Whether what is at `at`, after a whole condition, is the statement it guards.
    fn starts_statement(&self, at: usize) -> bool {
        self.src
            .get(at)
            .is_some_and(|&b| is_ident_start(b) || b == b'#')
    }

    /// What the condition from `from` on, which the target does not decide, guards. The names of a
    /// declaration right after the condition are noted, since where one ends and the other starts
    /// is not told apart.
    fn guarded(&mut self, from: usize) -> Option<Guarded> {
        let mut scan = Scan::new(self.src, from);
        let mut depth = 0usize;

        loop {
            let stops = if depth == 0 {
                &VALUE_STOPS
            } else {
                &NESTED_STOPS
            };

            match scan.next(stops)? {
                Hit::End | Hit::HereString | Hit::Note => return None,
                Hit::Directive(name) if depth == 0 => {
                    // `#if DEBUG #load "debug.jai";`: the statement starts here. `#exists(x)` and
                    // the like are part of the condition; what else may follow one is not told apart.
                    let start = from
                        + self.src[from..name.start]
                            .iter()
                            .rposition(|&b| b == b'#')?;

                    if matches!(&self.src[name], b"load" | b"import" | b"assert" | b"if") {
                        self.words(from, start)?;

                        return Some(Guarded::Statement(start));
                    }

                    if self.next(from) != start {
                        return None;
                    }
                }
                Hit::Directive(_) => {}
                Hit::Punct {
                    p,
                    at,
                    ..
                } => match p {
                    P::LBrace if depth == 0 => {
                        return self.guarded_before(from, at);
                    }
                    P::Semi if depth == 0 => {
                        self.words(from, at)?;

                        return Some(Guarded::Statement(at));
                    }
                    P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket => depth += 1,
                    P::RParen | P::RBracket | P::RBrace => depth = depth.checked_sub(1)?,
                    _ => {}
                },
            }
        }
    }

    /// What the condition from `from` on guards when the first `{` after it is at `open`: the block
    /// there, or in `#if DEBUG f :: () {` the declaration whose body it opens.
    fn guarded_before(&self, from: usize, open: usize) -> Option<Guarded> {
        let text = &self.src[from..open];
        let Some(colon) = text.iter().position(|&b| b == b':') else {
            return Some(Guarded::Block(open));
        };
        let before = text[..colon].trim_ascii_end();
        let name = before
            .iter()
            .rposition(|&b| !is_ident_char(b))
            .map_or(0, |at| at + 1);
        let condition = text[..name].trim_ascii_end();

        // The name follows a whole condition: a word, or a `)`.
        (name < before.len()
            && condition.len() < name
            && condition
                .last()
                .is_some_and(|&b| is_ident_char(b) || b == b')')
            && !text.contains(&b'"')
            && !text.contains(&b'/'))
        .then_some(Guarded::Statement(from + name))
    }

    /// Every word of `from..to`, as a name: one of them may be declared there.
    fn words(&mut self, from: usize, to: usize) -> Option<()> {
        let mut at = from;

        while at < to {
            if !is_ident_char(self.src[at]) {
                at += 1;
                continue;
            }

            let end = word_end(self.src, at);

            if self.src[at].is_ascii_digit() {
                at = end;
                continue;
            }

            let (word, _) = self.word(at)?;

            (word != b"operator").then_some(())?;
            self.outline.acts |= word == b"using";
            self.name(word);
            at = end;
        }

        Some(())
    }

    fn fold_or(&self, at: &mut usize) -> Option<bool> {
        let mut value = self.fold_and(at)?;

        while self.src[self.next(*at)..].starts_with(b"||") {
            *at = self.next(*at) + 2;
            value |= self.fold_and(at)?;
        }

        Some(value)
    }

    fn fold_and(&self, at: &mut usize) -> Option<bool> {
        let mut value = self.fold_test(at)?;

        while self.src[self.next(*at)..].starts_with(b"&&") {
            *at = self.next(*at) + 2;
            value &= self.fold_test(at)?;
        }

        Some(value)
    }

    /// `!(..)`, `(..)` or `OS == .TAG` / `CPU != .TAG`.
    fn fold_test(&self, at: &mut usize) -> Option<bool> {
        let src = self.src;
        let start = self.next(*at);

        match src.get(start)? {
            b'!' if src.get(self.next(start + 1)) == Some(&b'(') => {
                *at = start + 1;
                self.fold_test(at).map(|value| !value)
            }
            b'(' => {
                *at = start + 1;
                let value = self.fold_or(at)?;
                let close = self.next(*at);

                (src.get(close) == Some(&b')')).then_some(())?;
                *at = close + 1;
                Some(value)
            }
            _ => {
                let (subject, end) = self.word(start)?;
                let operator = self.next(end);
                let equal = match src.get(operator..operator + 2)? {
                    b"==" => true,
                    b"!=" => false,
                    _ => return None,
                };
                let dot = self.next(operator + 2);

                (src.get(dot) == Some(&b'.')).then_some(())?;
                let (tag, end) = self.word(self.next(dot + 1))?;

                if matches!(src.get(end), Some(b'.' | b'(' | b'[')) {
                    return None;
                }

                *at = end;
                self.target.compare(
                    std::str::from_utf8(subject).ok()?,
                    std::str::from_utf8(tag).ok()?,
                    equal,
                )
            }
        }
    }
}

/// What an `#if` guards.
enum Guarded {
    /// The block whose `{` is here.
    Block(usize),
    /// One statement, which starts here (or has been read up to here).
    Statement(usize),
}
