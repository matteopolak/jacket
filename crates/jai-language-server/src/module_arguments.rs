//! Completion of the parameter names in an `#import`'s argument lists:
//! `#import "Basic"()(MEMORY_DEBUGGER = true)`. The first list sets the module's parameters
//! (the first list of its `#module_parameters`), the second its program parameters (the
//! second list).
use jaic::ast::{Param, StmtKind};
use jaic::lexer::{P, Tok, Token};
use jaic::project::LinkSource;

use crate::analysis::Span;
use crate::session::Session;
use crate::{CompletionItem, CompletionKind, CompletionList, DocumentUri};

/// The argument list of an `#import` the cursor names a parameter in.
struct ImportArguments {
    /// Where the `#import`'s string starts: which of the document's links it is.
    string: usize,
    /// The cursor is in the second list (program parameters), not the first.
    program: bool,
    /// The labels already written in the list, to leave out.
    named: Vec<String>,
    /// The word being typed, to replace.
    word: Span,
    /// Where the list's `(` is.
    open: usize,
    /// The list holds nothing but the word being typed (and is closed, or ends the text).
    alone: bool,
}

/// The `#import` argument list whose label `byte` is in: right after its `(` or a `,`, or in
/// the name typed there, before any `=`. Found from tokens, so it works while the line does not
/// parse.
fn import_arguments(tokens: &[Token], text: &str, byte: usize) -> Option<ImportArguments> {
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let bytes = text.as_bytes();
    let mut start = byte;

    while start > 0 && word(bytes[start - 1]) {
        start -= 1;
    }

    let mut end = byte;

    while end < bytes.len() && word(bytes[end]) {
        end += 1;
    }

    // The tokens wholly before the word being typed.
    let before = tokens.partition_point(|t| (t.span.end as usize) <= start);
    let mut depth = 0usize;
    let mut open = None;
    // A depth-0 `=` after the last depth-0 `,`: the cursor is in a value, not a label.
    let mut in_value = false;
    let mut segment_done = false;

    for at in (0..before).rev() {
        match &tokens[at].tok {
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth += 1,
            Tok::Punct(P::LParen) if depth == 0 => {
                open = Some(at);
                break;
            }
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                depth = depth.checked_sub(1)?;
            }
            Tok::Punct(P::Semi) if depth == 0 => return None,
            Tok::Punct(P::Comma) if depth == 0 => segment_done = true,
            Tok::Punct(P::Eq) if depth == 0 && !segment_done => in_value = true,
            // Anything but the label (already excluded) before the cursor in this argument.
            _ if depth == 0 && !segment_done => return None,
            _ => {}
        }
    }

    if in_value {
        return None;
    }

    let open = open?;
    let (string, program) = match tokens.get(open.checked_sub(1)?)?.tok {
        Tok::Str(_) => (open - 1, false),
        Tok::Punct(P::RParen) => {
            // The second list: the token before the first list's `(` is the string.
            let mut depth = 0usize;
            let mut first = None;

            for at in (0..open - 1).rev() {
                match tokens[at].tok {
                    Tok::Punct(P::RParen) => depth += 1,
                    Tok::Punct(P::LParen) if depth == 0 => {
                        first = Some(at);
                        break;
                    }
                    Tok::Punct(P::LParen) => depth -= 1,
                    _ => {}
                }
            }

            let first = first?;

            match tokens.get(first.checked_sub(1)?)?.tok {
                Tok::Str(_) => (first - 1, true),
                _ => return None,
            }
        }
        _ => return None,
    };

    // The labels written in the list so far, before and after the cursor.
    let mut named = Vec::new();
    let mut depth = 0usize;
    let mut expect_label = true;
    let mut alone = true;

    for (at, token) in tokens.iter().enumerate().skip(open + 1) {
        let typed_word = (token.span.start as usize) >= start && (token.span.end as usize) <= end;

        if !(typed_word || depth == 0 && matches!(token.tok, Tok::Punct(P::RParen))) {
            alone = false;
        }

        match &token.tok {
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace | P::DotBracket) => {
                depth += 1;
                expect_label = false;
            }
            Tok::Punct(P::RParen) if depth == 0 => break,
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth = depth.saturating_sub(1),
            Tok::Punct(P::Comma) if depth == 0 => expect_label = true,
            Tok::Punct(P::Semi) if depth == 0 => break,
            Tok::Ident(name) if depth == 0 && expect_label => {
                let is_label =
                    matches!(tokens.get(at + 1).map(|t| &t.tok), Some(Tok::Punct(P::Eq)));
                let typed = (token.span.start as usize) <= byte && byte <= token.span.end as usize;

                if is_label && !typed {
                    named.push(name.as_str().to_owned());
                }

                expect_label = false;
            }
            _ => expect_label = false,
        }
    }

    Some(ImportArguments {
        string: tokens[string].span.start as usize,
        program,
        named,
        word: Span::new(start, end),
        open: tokens[open].span.start as usize,
        alone,
    })
}

/// What a completion item says of a module parameter: its declaration as written, on one line.
fn parameter_detail(text: &str, param: &Param, program: bool) -> String {
    let written = text
        .get(param.span.start as usize..param.span.end as usize)
        .unwrap_or_default()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let kind = if program {
        "program parameter"
    } else {
        "module parameter"
    };

    format!("{kind} {written}")
}

/// The comment lines directly above `at` (a parameter of a `#module_parameters` list), without
/// their `//`: what the module says about the parameter.
fn comment_above(text: &str, at: usize) -> Option<String> {
    let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);

    if !text[line_start..at].trim().is_empty() {
        return None;
    }

    let mut lines = Vec::new();
    let mut end = line_start;

    while end > 0 {
        let start = text[..end - 1].rfind('\n').map_or(0, |n| n + 1);
        let line = text[start..end - 1].trim();
        let Some(comment) = line.strip_prefix("//") else {
            break;
        };

        lines.push(comment.strip_prefix(' ').unwrap_or(comment).to_owned());
        end = start;
    }

    if lines.is_empty() {
        return None;
    }

    lines.reverse();
    Some(lines.join("\n"))
}

impl Session {
    /// The parameters of the module an `#import` names, when `byte` is where one of them is
    /// named in the `#import`'s first list (module parameters) or second list (program
    /// parameters). `None` anywhere else, for the other kinds of completion to answer.
    pub(crate) fn module_argument_completion(
        &self,
        uri: &DocumentUri,
        byte: usize,
    ) -> Option<CompletionList> {
        let (uri, doc) = self.document_entry(uri).ok()?;
        let arguments = import_arguments(&doc.syntax().lexed.tokens, &doc.text, byte)?;
        let link = self
            .analysis_for(uri)?
            .links
            .iter()
            .find(|l| l.string.start == arguments.string)?
            .clone();

        if !matches!(link.source, LinkSource::Import(_)) {
            return None;
        }

        let range = doc.index.range(&doc.text, arguments.word).ok()?;
        let target = self.link_target(uri, &link);
        let module = target.as_ref().and_then(|t| self.source(t));
        let Some(module) = module else {
            // An `#import` of a module that cannot be found: nothing to offer, and nothing else
            // belongs in a parameter name either.
            return Some(CompletionList::default());
        };
        let syntax = jaic::parser::Syntax::new(jaic::source::FileId(0), &module);
        let typed = doc.text[arguments.word.start..byte].to_lowercase();
        let has_equals = doc.text[arguments.word.end..]
            .trim_start_matches([' ', '\t'])
            .starts_with('=');
        let mut items = Vec::new();

        // Typed alone in the first list, a program parameter is offered too: accepting it
        // writes an empty first list and puts it in the second, where it belongs.
        let moved_range = arguments
            .alone
            .then(|| {
                doc.index
                    .range(&doc.text, Span::new(arguments.open, arguments.word.end))
                    .ok()
            })
            .flatten()
            .filter(|_| !arguments.program);

        for stmt in &syntax.parse.file.stmts {
            let StmtKind::ModuleParameters(header) = &stmt.kind else {
                continue;
            };

            for (params, is_program) in [(&header.params, false), (&header.runtime_params, true)] {
                let other_list = is_program != arguments.program;

                for param in params {
                    let Some(name) = &param.name else {
                        continue;
                    };
                    let name = name.name.as_str();

                    if !name.to_lowercase().starts_with(&typed)
                        || arguments.named.iter().any(|n| n == name)
                    {
                        continue;
                    }

                    let value = if has_equals {
                        name.to_owned()
                    } else {
                        format!("{name} = ")
                    };
                    let item = CompletionItem {
                        label: name.to_owned(),
                        kind: CompletionKind::Field,
                        detail: parameter_detail(&module, param, is_program),
                        documentation: comment_above(&module, param.span.start as usize),
                        insert_text: Some(value.clone()),
                        replace: Some(range),
                        ..CompletionItem::default()
                    };

                    if !other_list {
                        items.push(item);
                    } else if let Some(moved) = moved_range {
                        items.push(CompletionItem {
                            insert_text: Some(format!("()({value}")),
                            replace: Some(moved),
                            filter_text: Some(format!("({name}")),
                            label_description: Some("program parameter".into()),
                            ..item
                        });
                    }
                }
            }
        }

        Some(CompletionList {
            is_incomplete: false,
            items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Option<ImportArguments> {
        let byte = text.find('|').unwrap();
        let text = text.replace('|', "");
        let syntax = jaic::parser::Syntax::new(jaic::source::FileId(0), &text);

        import_arguments(&syntax.lexed.tokens, &text, byte)
    }

    #[test]
    fn finds_the_list_and_the_labels_around_the_cursor() {
        let first = at("#import \"Basic\"(|);").unwrap();

        assert!(!first.program);
        assert_eq!(first.string, 8);

        let second = at("#import \"Basic\"()(MEMORY_DEBUGGER = true, ENA|);").unwrap();

        assert!(second.program);
        assert_eq!(second.named, ["MEMORY_DEBUGGER"]);

        let named = at("M :: #import \"M\"(A = 1, |, C = (1 + 2));").unwrap();

        assert_eq!(named.named, ["A", "C"]);
    }

    #[test]
    fn not_in_a_value_or_another_call() {
        assert!(at("#import \"Basic\"(A = |);").is_none());
        assert!(at("#import \"Basic\"(A = f(|));").is_none());
        assert!(at("x := f(|);").is_none());
        assert!(at("#import \"Basic\";\nx := (|);").is_none());
    }
}
