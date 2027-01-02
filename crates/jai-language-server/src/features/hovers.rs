//! Hovers over expansions, links, directives, casts and contextual using filters.
use std::path::Path;

use jaic::ide::meta::{IdeEffects, IdeExpansion, IdeExpansionKind};

use super::directive_at;
use crate::DocumentUri;
use crate::analysis::TokenKind;
use crate::hover::{Block, HoverText, Inline};
use crate::session::Session;

/// What the `@Test` and `@Bench` notes do, for a hover over one (`note` is its spelling).
fn test_note_hover(note: &str) -> Option<HoverText> {
    let (about, how) = if jaic::test_notes::test_or_bench(note.strip_prefix('@')?)? {
        ("Run by `jacket bench`", "filter with `jacket bench <name>`")
    } else {
        (
            "Run by `jacket test`",
            "filter with `jacket test <name>`, or run just this one with `jacket test --exact <name>`",
        )
    };

    Some(HoverText::new(vec![
        Block::Code(note.into()),
        Block::Para(vec![Inline::Text(format!(
            "{about}; {how}. It is found by this note in any `.jai` file of the project, not by the folder it is in."
        ))]),
    ]))
}

/// The directive whose head holds `byte`: its token, the token's index and where the head ends.
/// The head is the directive and the flags written against it, as in `#run,stallable`.
fn directive_head_at(
    tokens: &[crate::analysis::Token],
    text: &str,
    byte: usize,
) -> Option<(usize, crate::analysis::Token, usize)> {
    let (here, _) = crate::session::tokens_at(tokens, byte).next()?;
    // A head is at most a directive and a few flags, three tokens each.
    let first = here.saturating_sub(6);

    for at in (first..=here).rev() {
        let token = tokens[at];

        if token.kind != TokenKind::Directive {
            continue;
        }

        let mut end = token.span.end;

        for pair in tokens[at + 1..].chunks(2) {
            let [comma, flag] = pair else {
                break;
            };

            if comma.span.start != end
                || comma.spelling(text) != ","
                || flag.kind != TokenKind::Ident
                || flag.span.start != comma.span.end
            {
                break;
            }

            end = flag.span.end;
        }

        return (token.span.start <= byte && byte <= end).then_some((at, token, end));
    }

    None
}

/// What a directive that takes a string literal produces, from the source `text[start..end]`
/// (the directive and its literal). `None` when `word` takes no literal or it does not lex.
///
/// `#char "0"` gives the quoted use and `48 (0x30)`.
fn operand_hover(word: &str, start: usize, end: usize, text: &str) -> Option<Vec<Block>> {
    if word != jaic::lexicon::directive::CHAR {
        return None;
    }

    let written = text.get(start..end)?;
    let tokens = jaic::lexer::lex(jaic::source::FileId(0), written).ok()?;
    let literal = tokens.iter().find_map(|t| match t.tok {
        jaic::lexer::Tok::Str(lit) => Some(tokens.literals().str(lit).clone()),
        _ => None,
    })?;
    let produced = match jaic::lexicon::char_literal_value(&literal) {
        Some(value) if u8::try_from(value).is_ok() => {
            format!("{value} (0x{value:02X}), type u8")
        }
        Some(value) => format!(
            "{value} (0x{value:02X}), which does not fit in u8: it needs a declared wider type"
        ),
        None => format!(
            "needs a string of exactly one character, found {} bytes",
            literal.len()
        ),
    };

    Some(vec![
        Block::Code(written.into()),
        Block::Para(vec![Inline::Text(format!("= {produced}"))]),
    ])
}

/// What a `#run` asked for that the editor did not do: the editor's answer is not the build's.
/// `None` when the value is the code's own.
pub(crate) fn needs_build(effects: &IdeEffects) -> Option<String> {
    let mut asked = Vec::new();

    if effects.process {
        asked.push("starts a process");
    }

    if effects.environment {
        asked.push("reads the environment");
    }

    (!asked.is_empty()).then(|| asked.join(" and "))
}

/// `seconds` since 1970 as the time of day, `HH:MM:SS` in UTC.
fn time_of_day(seconds: u64) -> String {
    let day = seconds % 86_400;

    format!("{:02}:{:02}:{:02}", day / 3600, day % 3600 / 60, day % 60)
}

/// The sentence a hover adds to a `#run` that read the clock: the value is a snapshot.
pub(crate) fn clock_note(effects: &IdeEffects) -> Option<String> {
    let at = effects.clock_at?;

    Some(format!(
        "Read the clock when last evaluated, at {} UTC (the build will use its own time).",
        time_of_day(at)
    ))
}

/// The sentence a hover adds to a `#run` that started a program: the value is what it answered
/// then.
pub(crate) fn ran_note(effects: &IdeEffects) -> Option<String> {
    let (command, at) = effects.ran.as_ref()?;
    let shown = if command.chars().count() > 80 {
        format!("{}...", command.chars().take(80).collect::<String>())
    } else {
        command.clone()
    };

    Some(format!(
        "Ran `{shown}` at {} UTC when last evaluated (the build runs it again).",
        time_of_day(*at)
    ))
}

/// What a `#run` that started a program the editor stopped shows in place of a value, and the
/// sentence that says why.
pub(crate) fn cut_short(effects: &IdeEffects) -> Option<(&'static str, &'static str)> {
    if effects.timed_out {
        Some((
            "timed out",
            "A program this code started ran longer than the editor allows and was stopped, so it shows no value: the build runs it to the end.",
        ))
    } else if effects.too_much_output {
        Some((
            "too much output",
            "A program this code started wrote more than the editor reads and was stopped, so it shows no value: the build reads all of it.",
        ))
    } else {
        None
    }
}

/// The sentence a hover adds to a `#run` the editor could not compute.
pub(crate) fn needs_build_note(why: &str) -> String {
    format!(
        "This code {why}, which the editor did not do, so it shows no value: the build runs it for real."
    )
}

impl Session {
    /// What an expansion produced, for a hover. Produced code comes last, in sections of
    /// its own (`expands to`, `prints`).
    fn describe(&self, uri: &DocumentUri, e: &IdeExpansion) -> HoverText {
        let text = self.document(uri).map_or("", |d| d.text.as_ref());
        let produced = |label: &str| -> Vec<Block> {
            let count = e.texts.len();

            e.texts
                .iter()
                .enumerate()
                .flat_map(|(i, t)| {
                    let label = if count == 1 {
                        label.to_string()
                    } else {
                        format!("{label} ({} of {count})", i + 1)
                    };
                    [Block::Section(label), Block::Code(t.clone())]
                })
                .collect()
        };
        let line = |parts: Vec<Inline>| HoverText::new(vec![Block::Para(parts)]);
        let directive_said = |directive: &str, said: &str| {
            line(vec![
                Inline::Code(format!("#{directive}")),
                Inline::Text(said.into()),
            ])
        };

        match e.kind {
            IdeExpansionKind::Insert => {
                if e.texts.iter().all(|t| t.trim().is_empty()) {
                    directive_said(jaic::lexicon::directive::INSERT, " inserts nothing")
                } else {
                    let mut blocks = vec![Block::Code(jaic::lexicon::spelled::INSERT.into())];

                    blocks.extend(produced("expands to"));
                    HoverText::new(blocks)
                }
            }
            IdeExpansionKind::Macro => {
                let mut blocks = vec![Block::Code(e.detail.clone())];

                blocks.extend(produced("expands to"));
                HoverText::new(blocks)
            }
            IdeExpansionKind::Run => {
                let mut blocks = if let Some((label, note)) = cut_short(&e.effects) {
                    vec![
                        Block::Para(vec![
                            Inline::Code(jaic::lexicon::spelled::RUN.into()),
                            Inline::Text(format!(" ({label})")),
                        ]),
                        Block::Note(vec![Inline::Text(note.into())]),
                    ]
                } else if let Some(why) = needs_build(&e.effects) {
                    vec![
                        Block::Para(vec![
                            Inline::Code(jaic::lexicon::spelled::RUN.into()),
                            Inline::Text(format!(" needs the build ({why})")),
                        ]),
                        Block::Note(vec![Inline::Text(needs_build_note(&why))]),
                    ]
                } else if e.texts.iter().all(String::is_empty) {
                    directive_said(jaic::lexicon::directive::RUN, " returns nothing").blocks
                } else if e.texts.len() > 1 {
                    vec![
                        Block::Para(vec![
                            Inline::Code(jaic::lexicon::spelled::RUN.into()),
                            Inline::Text(" values (".into()),
                            Inline::Code(e.detail.clone()),
                            Inline::Text("):".into()),
                        ]),
                        Block::Code(e.texts.join("\n")),
                    ]
                } else {
                    vec![Block::Code(format!("#run = {}: {}", e.texts[0], e.detail))]
                };

                for note in [clock_note(&e.effects), ran_note(&e.effects)]
                    .into_iter()
                    .flatten()
                {
                    blocks.push(Block::Note(vec![Inline::Text(note)]));
                }

                if !e.output.is_empty() {
                    blocks.push(Block::Section("prints".into()));
                    blocks.push(Block::Output(e.output.trim_end().into()));
                }

                HoverText::new(blocks)
            }
            IdeExpansionKind::If => {
                let directive = directive_at(text, e.span.start as usize)
                    .unwrap_or(jaic::lexicon::directive::IF);
                let said = if e.texts.len() > 1 {
                    ": the condition is true for some instances and false for others"
                } else if directive == jaic::lexicon::directive::ASSERT {
                    match e.texts[0].as_str() {
                        "true" => ": the condition holds",
                        _ => ": the condition fails",
                    }
                } else {
                    match e.texts[0].as_str() {
                        "true" => ": the condition is true, the first branch is compiled",
                        _ => ": the condition is false, the else branch is compiled",
                    }
                };

                directive_said(directive, said)
            }
        }
    }

    /// The file a `#import` / `#load` string names, as the compiler reads it.
    pub(crate) fn link_hover(
        &self,
        uri: &DocumentUri,
        byte: usize,
    ) -> Option<(usize, usize, HoverText)> {
        let analysis = self.analysis_for(uri)?;
        let link = analysis
            .links
            .iter()
            .find(|l| l.string.start <= byte && byte <= l.string.end)?;
        let doc = self.document(uri).ok()?;
        let target = self.link_target(uri, link)?;
        let shown = doc
            .text
            .get(link.string.start..link.string.end)?
            .to_string();
        let path = Path::new(target.path());
        let shown_path = self
            .workspace_folders
            .iter()
            .find_map(|f| path.strip_prefix(f).ok())
            .unwrap_or(path)
            .display()
            .to_string();

        Some((
            link.string.start,
            link.string.end,
            HoverText::new(vec![
                Block::Code(shown),
                Block::Para(vec![Inline::Code(shown_path)]),
            ]),
        ))
    }

    /// Hover over `#insert`, `#run`, `#if`, `#ifx` or `#assert`: what it produced.
    pub(crate) fn directive_hover(
        &self,
        uri: &DocumentUri,
        byte: usize,
    ) -> Option<(usize, usize, HoverText)> {
        let analysis = self.analysis_for(uri)?;
        let doc = self.document(uri).ok()?;
        let (at, token, end) = directive_head_at(&analysis.tokens, &doc.text, byte)?;

        if let Some(text) = test_note_hover(token.spelling(&doc.text)) {
            return Some((token.span.start, token.span.end, text));
        }

        let word = directive_at(&doc.text, token.span.start)?;
        let expansion = matches!(
            word,
            jaic::lexicon::directive::INSERT
                | jaic::lexicon::directive::RUN
                | jaic::lexicon::directive::IF
                | "ifx"
                | jaic::lexicon::directive::ASSERT
        )
        .then(|| {
            self.expansions(uri)
                .into_iter()
                .filter(|e| e.span.start as usize == token.span.start)
                .min_by_key(|e| e.span.end - e.span.start)
        })
        .flatten();
        let text = if let Some(e) = expansion {
            self.describe(uri, &e)
        } else {
            let about = jaic::lexicon::directive_about(word)?;
            let operand = analysis
                .tokens
                .get(at + 1)
                .filter(|next| next.kind == TokenKind::String)
                .and_then(|next| operand_hover(word, token.span.start, next.span.end, &doc.text));
            let mut blocks = operand.unwrap_or_else(|| vec![Block::Code(format!("#{word}"))]);

            blocks.push(Block::Para(vec![Inline::Text(format!("{about}."))]));
            HoverText::new(blocks)
        };

        Some((token.span.start, end, text))
    }

    /// Hover over a cast flag: `trunc` of `cast,trunc(u8) x` or `x.(u8, trunc)`.
    pub(crate) fn cast_flag_hover(
        &self,
        text: &str,
        byte: usize,
    ) -> Option<(usize, usize, HoverText)> {
        let word = jaic::lexicon::is_identifier_char;

        if !text.is_char_boundary(byte) {
            return None;
        }

        let start = text[..byte]
            .char_indices()
            .rfind(|&(_, c)| !word(c))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let end = text[byte..]
            .find(|c: char| !word(c))
            .map_or(text.len(), |i| byte + i);
        let flag = &text[start..end];
        let about = jaic::lexicon::cast_flag_about(flag)?;
        let before = text[..start].trim_end().strip_suffix(',')?.trim_end();
        let after = text[end..].trim_start();
        let chained = ["cast", "xx"]
            .into_iter()
            .chain(jaic::lexicon::CAST_FLAGS.iter().map(|(name, _)| *name))
            .any(|w| before.ends_with(w) && !before[..before.len() - w.len()].ends_with(word));
        let line = jaic::source::line_start(text, start);
        let in_dot_cast = after.starts_with([')', ',']) && text[line..start].contains(".(");

        if !chained && !in_dot_cast {
            return None;
        }

        Some((
            start,
            end,
            HoverText::new(vec![
                Block::Code(format!("cast,{flag}")),
                Block::Para(vec![Inline::Text(format!("Cast flag: {about}."))]),
            ]),
        ))
    }

    /// Filter names are contextual modifiers, not reserved words. Use lexer tokens so
    /// comments and whitespace are allowed without treating string contents as syntax.
    pub(crate) fn using_filter_hover(
        &self,
        uri: &DocumentUri,
        byte: usize,
    ) -> Option<(usize, usize, HoverText)> {
        let analysis = self.analysis_for(uri)?;
        let doc = self.document(uri).ok()?;
        let (index, token) = crate::session::tokens_at(&analysis.tokens, byte)
            .find(|(_, t)| t.kind == TokenKind::Ident)?;
        let [using, comma] = analysis.tokens.get(index.checked_sub(2)?..index)? else {
            return None;
        };

        if using.spelling(&doc.text) != "using" || comma.spelling(&doc.text) != "," {
            return None;
        }

        let name = token.spelling(&doc.text);
        let about = jaic::lexicon::using_filter_about(name)?;

        Some((
            token.span.start,
            token.span.end,
            HoverText::new(vec![
                Block::Code(format!("using,{name}")),
                Block::Para(vec![Inline::Text(format!("Using filter: {about}."))]),
            ]),
        ))
    }

    /// Hover inside an expansion's operand where no name is (an `#insert` string, say).
    pub(crate) fn expansion_hover(
        &self,
        uri: &DocumentUri,
        byte: usize,
    ) -> Option<(usize, usize, HoverText)> {
        let e = self.expansion_at(uri, byte)?;

        Some((
            e.span.start as usize,
            e.span.end as usize,
            self.describe(uri, &e),
        ))
    }

    /// `hover` (of the name at `start`) followed by the expansion of the macro call it starts.
    pub(crate) fn with_macro_expansion(
        &self,
        uri: &DocumentUri,
        start: usize,
        mut hover: HoverText,
    ) -> HoverText {
        if let Some(e) = self
            .expansions(uri)
            .into_iter()
            .find(|e| e.kind == IdeExpansionKind::Macro && e.span.start as usize == start)
        {
            hover
                .blocks
                .extend_from_slice(self.describe(uri, &e).sections());
        }

        hover
    }
}
