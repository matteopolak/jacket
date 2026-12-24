//! The edit generators of the incremental-equals-fresh checker: each is a scenario that sends
//! edits and compares the server with a fresh one after the states it names.

use jai_language_server::TextEdit;

use super::super::{Position, Range, byte_of, here_strings, pos_of};
use super::{Choices, Edit, Fuzz, Op, World};

/// Text that changes how the rest of a file reads: closers, openers, and common words.
const PIECES: &[&str] = &[
    "",
    "{",
    "}",
    "(",
    ")",
    ";",
    "x",
    "0",
    "\"",
    "/*",
    "*/",
    "//",
    " :: ",
    ", ",
    "->",
    "int",
    "return ",
    "\n",
    "#string END\n",
    ".",
    "=",
];

const OPENERS: &[(&str, &str)] = &[
    ("/*", "*/"),
    ("\"", "\""),
    ("{", "}"),
    ("(", ")"),
    ("#string END\n", "\nEND\n"),
];

/// Byte ranges of the words and punctuation marks of `text`.
fn tokens(text: &str) -> Vec<(usize, usize)> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut chars = text.char_indices().peekable();

    while let Some((start, c)) = chars.next() {
        if c.is_whitespace() {
            continue;
        }

        let mut end = start + c.len_utf8();

        if word(c) {
            while let Some(&(at, n)) = chars.peek() {
                if !word(n) {
                    break;
                }

                end = at + n.len_utf8();
                chars.next();
            }
        }

        out.push((start, end));
    }

    out
}

/// Line-granular top-level declarations: from a line that starts at column 0 to the line where
/// every bracket it opened is closed.
fn declarations(text: &str) -> Vec<(usize, usize)> {
    let strings = here_strings(text);
    let mut out = Vec::new();
    let (mut depth, mut start, mut offset, mut comment) = (0i32, None, 0, false);

    for line in text.split_inclusive('\n') {
        let at = offset;

        offset += line.len();

        if strings.iter().any(|&(a, b)| a <= at && at < b) {
            continue;
        }

        let body = line.trim_end();

        if comment {
            comment = !body.contains("*/");
            continue;
        }

        if body.trim_start().starts_with("/*") && !body.contains("*/") {
            comment = true;
            continue;
        }

        if depth == 0 && (body.is_empty() || body.starts_with([' ', '\t', '/', '#', '}'])) {
            continue;
        }

        if depth == 0 {
            start = Some(at);
        }

        let mut quoted = false;
        let mut previous = ' ';

        for c in body.chars() {
            match c {
                '"' if previous != '\\' => quoted = !quoted,
                '/' if !quoted && previous == '/' => break,
                '{' | '(' | '[' if !quoted => depth += 1,
                '}' | ')' | ']' if !quoted => depth -= 1,
                _ => {}
            }

            previous = c;
        }

        if depth <= 0 {
            depth = 0;

            if let Some(s) = start.take() {
                out.push((s, offset));
            }
        }
    }

    out
}

fn edit(text: &str, from: usize, to: usize, new: &str) -> Edit {
    Edit {
        start: pos_of(text, from),
        end: pos_of(text, to),
        text: new.to_string(),
    }
}

/// The change that applies a code action's edits (they refer to the text as it is now) to the
/// document they name: last position first, so each is still where the fix meant it. `None` when
/// they name another file, lie outside the text or overlap.
pub(super) fn fix_change(world: &World, target: &str, edits: &[TextEdit]) -> Option<Op> {
    let doc = world.uris.iter().position(|u| u.as_str() == target)?;
    let text = &world.texts[doc];
    let mut spans = Vec::new();

    for e in edits {
        let (a, b) = (byte_of(text, e.range.start)?, byte_of(text, e.range.end)?);

        if a > b {
            return None;
        }

        spans.push((a, b, e.new_text.as_str()));
    }

    let mut order: Vec<usize> = (0..spans.len()).collect();

    order.sort_by_key(|&i| (spans[i].0, i));

    if spans.is_empty() || order.windows(2).any(|w| spans[w[0]].1 > spans[w[1]].0) {
        return None;
    }

    Some(Op::Change {
        doc,
        edits: order
            .iter()
            .rev()
            .map(|&i| edit(text, spans[i].0, spans[i].1, spans[i].2))
            .collect(),
    })
}

/// Live bytes (as `live` counts them) after each of `cycles` rounds of: a token edit and a quick
/// fix in every document, each followed by what an editor asks and undone exactly. Answers are
/// cached per version, so a server that keeps the texts it was edited away from grows by a copy
/// per round; one that does not settles after the first rounds.
pub(crate) fn undo_cycles(
    input: &super::super::Input<'_>,
    cycles: usize,
    probes: usize,
    live: &dyn Fn() -> usize,
) -> Vec<usize> {
    let Ok(mut world) = World::new(input, probes) else {
        return Vec::new();
    };
    let mut clock = super::super::Clock::new(std::time::Duration::from_secs(60), None);
    let mut out = Vec::new();

    world.observe(&world.session, &world.texts, &mut clock);

    for _ in 0..cycles {
        for doc in 0..world.texts.len() {
            let text = world.texts[doc].clone();
            let uri = world.uris[doc].clone();
            let mut ops = Vec::new();

            if let Some(&(a, b)) = tokens(&text).get(tokens(&text).len() / 3) {
                ops.push(Op::Change {
                    doc,
                    edits: vec![edit(&text, a, b, "x")],
                });
            }

            let whole = Range {
                start: Position::default(),
                end: pos_of(&text, text.len()),
            };

            for action in world
                .session
                .code_actions(&uri, whole)
                .unwrap_or_default()
                .iter()
                .take(2)
            {
                if let Some((target, edits)) = &action.edit
                    && let Some(op) = fix_change(&world, target, edits)
                {
                    ops.push(op);
                }
            }

            for op in ops {
                if let Ok(undo) = world.apply(&op) {
                    world.warm(&mut clock, &op);
                    world.observe(&world.session, &world.texts, &mut clock);
                    let _ = world.apply(&undo);

                    world.observe(&world.session, &world.texts, &mut clock);
                }
            }
        }

        out.push(live());
    }

    out
}

impl<C: Choices> Fuzz<'_, C> {
    fn pick<'x, T>(&mut self, items: &'x [T]) -> Option<&'x T> {
        (!items.is_empty()).then(|| &items[self.choices.below(items.len())])
    }

    fn doc(&mut self) -> usize {
        self.choices.below(self.world.texts.len())
    }

    fn change(&self, doc: usize, edits: Vec<Edit>) -> Op {
        Op::Change {
            doc,
            edits,
        }
    }

    /// A random word or punctuation mark of `text`.
    fn token(&mut self, doc: usize) -> Option<(usize, usize)> {
        let all = tokens(&self.world.texts[doc]);

        self.pick(&all).copied()
    }

    /// A piece of text to insert: a word from the file or one of the fixed pieces.
    fn piece(&mut self, doc: usize) -> String {
        if self.choices.chance(1, 2)
            && let Some((a, b)) = self.token(doc)
        {
            return self.world.texts[doc][a..b].to_string();
        }

        self.pick(PIECES).copied().unwrap_or("").to_string()
    }

    /// Where the replacement of a token would start and end, with the text it gets.
    fn replacement(&mut self, doc: usize) -> Option<Edit> {
        let (a, mut b) = self.token(doc)?;
        let text = self.world.texts[doc].clone();

        if self.choices.chance(1, 4) {
            // Past the next token as well.
            if let Some(&(_, end)) = tokens(&text).iter().find(|&&(s, _)| s >= b) {
                b = end;
            }
        }

        let new = if self.choices.chance(1, 3) {
            String::new()
        } else {
            self.piece(doc)
        };

        Some(edit(&text, a, b, &new))
    }

    /// Runs one scenario, chosen by the choices.
    pub(super) fn scenario(&mut self) {
        if self.config.declarations_only {
            return self.declaration_edits();
        }

        if self.config.comments_only {
            return self.comment_edits();
        }

        match self.choices.below(10) {
            0 => self.edit_undo_redo(),
            1 => self.quick_fix(),
            2 => self.move_declaration(),
            3 => self.open_literal(),
            4 => self.type_through(),
            5 => self.multi_edit(),
            6 => self.replace_whole(),
            7 => self.splices(),
            8 => self.comment_edits(),
            _ => self.settings(),
        }
    }

    /// An edit, its exact undo, and the edit again.
    fn edit_undo_redo(&mut self) {
        let doc = self.doc();
        let Some(e) = self.replacement(doc) else {
            return;
        };
        let forward = self.change(doc, vec![e]);

        let Some(undo) = self.act("edit", forward.clone()) else {
            return;
        };

        self.check("after the edit");
        self.act("undo", undo.clone());
        self.check("after the undo");
        self.act("redo", forward);
        self.check("after the redo");
        self.act("undo again", undo);
        self.check("after the second undo");
    }

    /// Applies what a quick fix offers (every action of a range that has a diagnostic, a few of
    /// the whole file's), then undoes it.
    fn quick_fix(&mut self) {
        let doc = self.doc();
        let uri = self.world.uris[doc].clone();
        let diagnostics = self.world.session.diagnostics(&uri).unwrap_or_default();
        let text = self.world.texts[doc].clone();
        let range = if self.choices.chance(1, 5) || diagnostics.is_empty() {
            match self.token(doc) {
                Some((a, b)) if self.choices.chance(1, 2) => Range {
                    start: pos_of(&text, a),
                    end: pos_of(&text, b),
                },
                _ => Range {
                    start: Position::default(),
                    end: pos_of(&text, text.len()),
                },
            }
        } else {
            diagnostics[self.choices.below(diagnostics.len())].range
        };

        let actions = self
            .world
            .session
            .code_actions(&uri, range)
            .unwrap_or_default();
        let mut applied = Vec::new();

        for _ in 0..2 {
            let Some(action) = self.pick(&actions) else {
                break;
            };
            let Some((target, edits)) = &action.edit else {
                continue;
            };
            let Some(Op::Change {
                doc,
                edits,
            }) = fix_change(&self.world, target, edits)
            else {
                continue;
            };
            let title = action.title.clone();

            if let Some(undo) = self.act(format!("quick fix `{title}`"), self.change(doc, edits)) {
                self.check(&format!("after quick fix `{title}`"));
                applied.push((title, undo));
            }
        }

        for (title, undo) in applied.into_iter().rev() {
            self.act(format!("undo quick fix `{title}`"), undo);
            self.check(&format!("after undoing quick fix `{title}`"));
        }
    }

    /// Cut a whole declaration, paste it between two others (in the same file or another), and
    /// undo both.
    fn move_declaration(&mut self) {
        let from = self.doc();
        let all = declarations(&self.world.texts[from]);
        let Some(&(a, b)) = self.pick(&all) else {
            return;
        };
        let source = self.world.texts[from].clone();
        let clip = source[a..b].to_string();
        let Some(cut) = self.act(
            "cut a declaration",
            self.change(from, vec![edit(&source, a, b, "")]),
        ) else {
            return;
        };

        self.check("after the cut");
        let into = if self.choices.chance(1, 2) {
            from
        } else {
            self.doc()
        };
        let target = self.world.texts[into].clone();
        let mut places: Vec<usize> = vec![0, target.len()];

        places.extend(declarations(&target).iter().map(|&(s, _)| s));

        let at = *self.pick(&places).unwrap_or(&0);
        let paste = if self.choices.chance(1, 3) {
            // Under another name, so the pasted declaration does not collide.
            let renamed = clip.replacen(|c: char| c.is_alphabetic(), "z", 1);

            format!("{renamed}\n")
        } else {
            let separator = if at == target.len() && !target.ends_with('\n') {
                "\n"
            } else {
                ""
            };

            format!("{separator}{clip}")
        };

        if let Some(undo_paste) = self.act(
            "paste the declaration",
            self.change(into, vec![edit(&target, at, at, &paste)]),
        ) {
            self.check("after the paste");
            self.act("undo the paste", undo_paste);
            self.check("after undoing the paste");
        }

        self.act("undo the cut", cut);
        self.check("after undoing the cut");
    }

    /// Opens a comment or string (or a bracket) at a token, optionally closes it further on, then
    /// takes both back.
    fn open_literal(&mut self) {
        let doc = self.doc();
        let Some(&(open, close)) = self.pick(OPENERS) else {
            return;
        };
        let Some((a, _)) = self.token(doc) else {
            return;
        };
        let text = self.world.texts[doc].clone();
        let Some(undo_open) = self.act("open", self.change(doc, vec![edit(&text, a, a, open)]))
        else {
            return;
        };

        self.check(&format!("after opening `{}`", open.trim()));

        if self.choices.chance(2, 3) {
            let now = self.world.texts[doc].clone();
            let later: Vec<(usize, usize)> = tokens(&now)
                .into_iter()
                .filter(|&(s, _)| s > a + open.len())
                .collect();

            if let Some(&(s, _)) = self.pick(&later)
                && let Some(undo_close) =
                    self.act("close", self.change(doc, vec![edit(&now, s, s, close)]))
            {
                self.check(&format!("after closing with `{}`", close.trim()));
                self.act("undo the close", undo_close);
            }
        }

        self.act("undo the open", undo_open);
        self.check("after taking the literal back");
    }

    /// Types a few lines, one character per edit, into a body; the first of them opens a brace
    /// that stays open for a while. Then backspaces it all.
    fn type_through(&mut self) {
        let doc = self.doc();
        let text = self.world.texts[doc].clone();
        let lines: Vec<(usize, &str)> = text
            .split_inclusive('\n')
            .scan(0, |at, l| {
                let start = *at;

                *at += l.len();
                Some((start, l))
            })
            .filter(|(_, l)| l.starts_with([' ', '\t']) && l.trim().len() > 3)
            .collect();
        let (at, source) = match self.pick(&lines) {
            Some(&(at, line)) => (at, line.trim().to_string()),
            None => (text.len(), "x := 1;".to_string()),
        };
        let typed = format!(
            "{}{}\n{}",
            if self.choices.chance(1, 2) {
                "if x {\n"
            } else {
                ""
            },
            source.chars().take(40).collect::<String>(),
            if self.choices.chance(1, 2) {
                "}\n"
            } else {
                ""
            }
        );
        let mut cursor = at;
        let mut count = 0;
        let mut undo = Vec::new();

        for c in typed.chars() {
            let now = self.world.texts[doc].clone();
            let mut s = [0u8; 4];

            count += 1;

            if let Some(u) = self.act(
                if count % 7 == 0 {
                    "type"
                } else {
                    "type quietly"
                },
                self.change(doc, vec![edit(&now, cursor, cursor, c.encode_utf8(&mut s))]),
            ) {
                undo.push(u);
            }

            cursor += c.len_utf8();

            if count == typed.len() / 2 {
                self.check("halfway through typing");
            }
        }

        self.check("after typing");

        for u in undo.into_iter().rev() {
            self.act("backspace", u);
        }

        self.check("after backspacing");
    }

    /// Several ranges in one change, like a multi-cursor edit or a rename; then the exact undo.
    fn multi_edit(&mut self) {
        let doc = self.doc();
        let text = self.world.texts[doc].clone();
        let all = tokens(&text);
        let Some(&(a, b)) = self.pick(&all) else {
            return;
        };
        let word = &text[a..b];
        let mut spans: Vec<(usize, usize)> = all
            .iter()
            .copied()
            .filter(|&(s, e)| &text[s..e] == word)
            .take(6)
            .collect();

        if spans.len() < 2 {
            // Not a name that repeats: insert at several lines instead.
            spans = text
                .match_indices('\n')
                .map(|(i, _)| (i, i))
                .step_by(7)
                .take(4)
                .collect();
        }

        let new =
            if word.chars().all(|c| c.is_alphanumeric() || c == '_') && self.choices.chance(2, 3) {
                "renamed".to_string()
            } else {
                self.piece(doc)
            };
        // Last range first: every range is in the coordinates of the text before the change.
        let edits: Vec<Edit> = spans
            .iter()
            .rev()
            .map(|&(s, e)| edit(&text, s, e, &new))
            .collect();

        if edits.is_empty() {
            return;
        }

        let Some(undo) = self.act("edit several ranges", self.change(doc, edits)) else {
            return;
        };

        self.check("after the multi-range edit");
        self.act("undo", undo);
        self.check("after undoing the multi-range edit");
    }

    /// The whole text replaced by a variant of itself (a declaration dropped, two swapped), and
    /// then by the original.
    fn replace_whole(&mut self) {
        let doc = self.doc();
        let text = self.world.texts[doc].clone();
        let all = declarations(&text);
        let mut next = text.clone();

        match self.choices.below(3) {
            0 => {
                if let Some(&(a, b)) = self.pick(&all) {
                    next.replace_range(a..b, "");
                }
            }
            1 if all.len() >= 2 => {
                let i = self.choices.below(all.len() - 1);
                let ((a, b), (c, d)) = (all[i], all[i + 1]);

                next = format!(
                    "{}{}{}{}",
                    &text[..a],
                    &text[c..d],
                    &text[b..c],
                    &text[a..b]
                );
                next.push_str(&text[d..]);
            }
            _ => next.push_str("\nextra_declaration :: () -> int { return 1; }\n"),
        }

        let Some(undo) = self.act(
            "replace the whole file",
            Op::Replace {
                doc,
                text: next,
            },
        ) else {
            return;
        };

        self.check("after replacing the file");
        self.act("replace it back", undo);
        self.check("after replacing it back");
    }

    /// A few edits that each add, remove or replace one top-level declaration (a copy of one under
    /// a new name, one dropped, one renamed or given another type, one written over by another),
    /// each compared with a fresh server, then undone in reverse. A kept compile takes these in
    /// place (`Compiler::ide_replace_declarations`) or checks the program again, and either must
    /// answer as a fresh compile does.
    fn declaration_edits(&mut self) {
        const TYPES: &[&str] = &["int", "s64", "float", "string", "bool", "Body", "Shape"];

        let doc = self.doc();
        let mut undo = Vec::new();

        for step in 0..=self.choices.below(4) {
            let text = self.world.texts[doc].clone();
            let all = declarations(&text);
            let Some(&(a, b)) = self.pick(&all) else {
                break;
            };
            let clip = text[a..b].to_string();
            let name: String = clip
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let fresh = format!("zz_{}_{}", self.script.len(), step);
            // Where a new declaration goes: before a declaration, or at the end.
            let mut places: Vec<usize> = all.iter().map(|&(s, _)| s).collect();

            places.push(text.len());

            let at = *self.pick(&places).unwrap_or(&text.len());
            let lead = if at == text.len() && !text.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            // A copy of a polymorphic declaration is left out: a procedure nothing instantiates is
            // sketched beside the instances, and which of them a hover on the type parameters of
            // a polymorphic struct shows depends on the order they were recorded in (a gap kept
            // in the project's open work).
            let copyable = !clip.contains('$');
            let kind = match self.choices.below(7) {
                1 | 2 | 3 | 5 if !copyable => 6,
                kind => kind,
            };
            let (label, change) = match kind {
                0 => ("remove a declaration", edit(&text, a, b, "")),
                1 => (
                    "add a copy of a declaration under a new name",
                    edit(
                        &text,
                        at,
                        at,
                        &format!("{lead}{}", clip.replacen(&name, &fresh, 1)),
                    ),
                ),
                2 => (
                    "add a copy of a declaration under its own name",
                    edit(&text, at, at, &format!("{lead}{clip}")),
                ),
                3 if !name.is_empty() => (
                    "rename a declaration",
                    edit(&text, a, a + name.len(), &fresh),
                ),
                4 => {
                    let header = clip.split('\n').next().unwrap_or("").to_string();
                    let from = TYPES.iter().find(|t| header.contains(*t)).copied();
                    let to = *self.pick(TYPES).unwrap_or(&"int");

                    match from {
                        Some(from) => (
                            "change a type in a declaration's header",
                            edit(&text, a, a + header.len(), &header.replacen(from, to, 1)),
                        ),
                        None => (
                            "add a constant",
                            edit(&text, at, at, &format!("{lead}{fresh} :: {};\n", step + 1)),
                        ),
                    }
                }
                5 => {
                    // Another declaration's text under this one's name.
                    let Some(&(c, d)) = self.pick(&all) else {
                        break;
                    };
                    let other = &text[c..d];

                    if other.contains('$') {
                        break;
                    }

                    let other_name: String = other
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();

                    (
                        "write another declaration over one",
                        edit(&text, a, b, &other.replacen(&other_name, &name, 1)),
                    )
                }
                _ => (
                    "add a constant",
                    edit(&text, at, at, &format!("{lead}{fresh} :: {};\n", step + 1)),
                ),
            };

            if let Some(u) = self.act(label, self.change(doc, vec![change])) {
                self.check(&format!("after: {label}"));
                undo.push(u);
            }
        }

        for u in undo.into_iter().rev() {
            self.act("undo a declaration edit", u);
        }

        self.check("after undoing the declaration edits");
    }

    /// A few edits of white space and comments (blank lines added and taken out, whole comments,
    /// one typed a character at a time), each compared with a fresh server, then undone in
    /// reverse. A kept compile moves over most of these without checking anything again.
    fn comment_edits(&mut self) {
        const COMMENTS: &[&str] = &[
            "// note",
            "/* note */",
            "/* two\nlines */",
            "// TODO: note",
            "// jailint: allow(unused_variable)",
            "/*",
        ];

        let doc = self.doc();
        let mut undo = Vec::new();

        for _ in 0..=self.choices.below(5) {
            let text = self.world.texts[doc].clone();
            let mut starts = vec![0];

            starts.extend(text.match_indices('\n').map(|(at, _)| at + 1));

            let at = *self.pick(&starts).unwrap_or(&0);
            let end = text[at..].find('\n').map_or(text.len(), |n| at + n);
            let comment = self.pick(COMMENTS).copied().unwrap_or("//");
            let (label, change) = match self.choices.below(6) {
                0 => ("add a blank line", edit(&text, at, at, "\n")),
                1 if at == end && end < text.len() => {
                    ("remove a blank line", edit(&text, at, end + 1, ""))
                }
                2 => (
                    "add a comment line",
                    edit(&text, at, at, &format!("{comment}\n")),
                ),
                3 => (
                    "add a comment after a line",
                    edit(&text, end, end, &format!(" {comment}")),
                ),
                4 => match self.token(doc) {
                    Some((a, _)) => ("add a comment before a token", edit(&text, a, a, "/**/ ")),
                    None => continue,
                },
                _ => {
                    self.type_comment(doc, at, &mut undo);
                    continue;
                }
            };

            if let Some(u) = self.act(label, self.change(doc, vec![change])) {
                self.check(&format!("after: {label}"));
                undo.push(u);
            }
        }

        for u in undo.into_iter().rev() {
            self.act("undo a comment edit", u);
        }

        self.check("after undoing the comment edits");
    }

    /// Types a line comment at `at`, a character at a time.
    fn type_comment(&mut self, doc: usize, at: usize, undo: &mut Vec<Op>) {
        const TYPED: &str = "// why\n";

        for (n, c) in TYPED.char_indices() {
            let text = self.world.texts[doc].clone();
            let change = edit(&text, at + n, at + n, &c.to_string());

            let Some(u) = self.act("type a comment", self.change(doc, vec![change])) else {
                return;
            };

            undo.push(u);

            // The first slash, the first word and the finished line.
            if matches!(n, 0 | 3) || c == '\n' {
                self.check("while typing a comment");
            }
        }
    }

    /// A few random splices at token boundaries, checked together and then undone in reverse.
    fn splices(&mut self) {
        let doc = self.doc();
        let mut undo = Vec::new();

        for _ in 0..=self.choices.below(4) {
            let text = self.world.texts[doc].clone();
            let toks = tokens(&text);
            let e = match self.choices.below(3) {
                0 => self.replacement(doc),
                1 => {
                    // Swap two neighbours.
                    let i = self.choices.below(toks.len().max(2) - 1);

                    toks.get(i..i + 2).map(|w| {
                        let (a, b, c, d) = (w[0].0, w[0].1, w[1].0, w[1].1);

                        edit(
                            &text,
                            a,
                            d,
                            &format!("{}{}{}", &text[c..d], &text[b..c], &text[a..b]),
                        )
                    })
                }
                _ => {
                    let piece = self.piece(doc);

                    self.token(doc).map(|(a, _)| edit(&text, a, a, &piece))
                }
            };

            if let Some(e) = e
                && let Some(u) = self.act("splice", self.change(doc, vec![e]))
            {
                undo.push(u);
            }
        }

        self.check("after the splices");

        for u in undo.into_iter().rev() {
            self.act("undo a splice", u);
        }

        self.check("after undoing the splices");
    }

    /// Changes `jacket.toml` (lint settings, a broken file, an empty one) and puts it back.
    fn settings(&mut self) {
        let Some(original) = self.world.setup.first().cloned() else {
            return;
        };
        let next = match self.choices.below(4) {
            0 => format!(
                "{original}\n[lint]\nmax-complexity = {}\n",
                1 + self.choices.below(4)
            ),
            1 => format!("{original}\n[lint\n"),
            2 => String::new(),
            _ => format!("{original}\n[lint]\nmax-complexity = 2\n[format]\nindent = 2\n"),
        };
        let Some(undo) = self.act(
            "change jacket.toml",
            Op::Settings {
                text: next,
            },
        ) else {
            return;
        };

        self.check("after changing jacket.toml");
        self.act("restore jacket.toml", undo);
        self.check("after restoring jacket.toml");
    }
}
