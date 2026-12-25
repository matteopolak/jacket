//! Code actions and inlay hints.
use jaic::ide::meta::IdeExpansionKind;

use super::{
    HINT_CHARS, ambiguous_params, clip, inferred_name_ends, inline_insert, literal, span_of,
};
use crate::refactor::keeps_comments;
use crate::session::{Session, contains};
use crate::{CodeAction, Command, DocumentUri, Error, InlayHint, InlayHintKind, Range, TextEdit};

impl Session {
    /// Show an expansion; inline an `#insert` or a `#run` value; add an `#import` an unknown name
    /// needs; apply a lint's fix, or all.
    pub fn code_actions(&self, uri: &DocumentUri, range: Range) -> Result<Vec<CodeAction>, Error> {
        self.code_actions_in(uri, range, &crate::lints::ActionContext::default())
    }

    /// [`Session::code_actions`] limited to what `context` asks for.
    pub fn code_actions_in(
        &self,
        uri: &DocumentUri,
        range: Range,
        context: &crate::lints::ActionContext,
    ) -> Result<Vec<CodeAction>, Error> {
        let mut actions = self.all_code_actions(uri, range, context)?;
        let doc = self.document(uri)?;

        // Whatever an action rewrites, it replaces only the parts that change.
        for action in &mut actions {
            if let Some((target, edits)) = action.edit.take() {
                let edits = if target == uri.as_str() {
                    crate::minimal_edits::minimize(&doc.text, &doc.index, edits)
                } else {
                    edits
                };

                action.edit = Some((target, edits));
            }
        }


        actions.retain(|a| match a.kind {
            Some(kind) => context.wants(kind),
            None => context.only.is_none(),
        });
        Ok(actions)
    }

    fn all_code_actions(
        &self,
        uri: &DocumentUri,
        range: Range,
        context: &crate::lints::ActionContext,
    ) -> Result<Vec<CodeAction>, Error> {
        let doc = self.document(uri)?;
        let start = doc.index.byte(&doc.text, range.start);
        let end = doc.index.byte(&doc.text, range.end);
        let text = &doc.text;
        let mut fixes = self.suggestion_actions(uri, start, end, context);

        fixes.extend(self.lint_actions(uri, start, end, context));
        let switch_fixes = self.complete_switch_actions(uri, start, end, context);
        let fixed_switch = !switch_fixes.is_empty();

        fixes.extend(switch_fixes);

        if context
            .only
            .as_ref()
            .is_none_or(|only| only.iter().any(|k| k.starts_with("refactor")))
        {
            // The quick fix already adds the cases of a switch with an error.
            fixes.extend(self.refactor_actions(
                uri,
                start,
                end,
                if fixed_switch {
                    crate::refactor::Pick::AllButFillSwitch
                } else {
                    crate::refactor::Pick::All
                },
            ));
        }

        let Some(e) = self
            .expansions(uri)
            .into_iter()
            .filter(|e| {
                let s = span_of(e);
                contains(s, start) || (start <= s.start && s.end <= end && start < end)
            })
            .min_by_key(|e| e.span.end - e.span.start)
        else {
            return Ok(fixes);
        };
        let span = span_of(&e);
        let Some(at) = self.range_of(uri, span) else {
            return Ok(fixes);
        };
        let mut actions = Vec::new();

        if e.kind != IdeExpansionKind::If {
            let what = match e.kind {
                IdeExpansionKind::Macro => format!("Show expansion of {}", e.detail),
                IdeExpansionKind::Run => "Show #run result".into(),
                _ => "Show #insert expansion".into(),
            };

            actions.push(CodeAction {
                title: what.clone(),
                kind: None,
                edit: None,
                command: Some(Command::at(
                    what,
                    "jai.showExpansion",
                    uri.as_str(),
                    at.start,
                )),
                ..CodeAction::default()
            });
        }

        let single = e.texts.len() == 1;
        let edit = match e.kind {
            IdeExpansionKind::Insert if single => {
                inline_insert(text, span, &e.texts[0]).map(|(s, t)| ("Inline #insert", s, t))
            }
            IdeExpansionKind::Run if single => e
                .literal
                .clone()
                .filter(|_| {
                    e.output.is_empty()
                        && !e.effects.stand_in()
                        && !e.effects.cut_short()
                        && e.effects.clock_at.is_none()
                        && e.effects.ran.is_none()
                })
                .and_then(|lit| typed_literal(&e.detail, lit))
                .map(|lit| ("Replace #run with its value", span, lit)),
            _ => None,
        };

        if let Some((title, span, new_text)) = edit
            && keeps_comments(
                text,
                &doc.syntax().lexed.comments,
                &[(span.start, span.end)],
                &[&new_text],
            )
            && let Some(range) = self.range_of(uri, span)
        {
            actions.push(CodeAction {
                title: title.into(),
                kind: Some("refactor.inline"),
                edit: Some((
                    uri.as_str().into(),
                    vec![TextEdit {
                        range,
                        new_text,
                    }],
                )),
                command: None,
                ..CodeAction::default()
            });
        }

        actions.extend(fixes);
        Ok(actions)
    }

    // Inlay hints

    /// Inferred types of `x := value`, parameter names of literal arguments, and `#run` values.
    /// While the program's compile is out of the cache, the hints its last one gave for the
    /// same range answer (see `decorations`).
    pub fn typed_hints(&self, uri: &DocumentUri, range: Range) -> Result<Vec<InlayHint>, Error> {
        self.document(uri)?;

        if let Some(good) = self.hints_of_last_parse(uri, range) {
            return Ok(good);
        }

        if let Some(kept) = self.kept_hints(uri, range) {
            return Ok(kept);
        }

        let hints = self.checked_hints(uri, range)?;

        self.keep_hints(uri, range, &hints);
        self.remember_hints_of_parse(uri, range, &hints);
        Ok(hints)
    }

    fn checked_hints(&self, uri: &DocumentUri, range: Range) -> Result<Vec<InlayHint>, Error> {
        let doc = self.document(uri)?;
        let text = &doc.text;
        let first = doc.index.byte(text, range.start);
        let last = doc.index.byte(text, range.end);
        let Some((types, consts, calls, expansions, loop_names, placement)) =
            self.checked(uri, |a, placement| {
                let (mut types, mut consts, mut calls, mut expansions, mut loops) =
                    (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());

                for (f, within) in placement.parts(first..last) {
                    expansions.extend(
                        a.compiler
                            .ide_expansions(f)
                            .into_iter()
                            .filter(|e| e.span.start <= within.end && within.start <= e.span.end),
                    );
                    loops.extend(
                        a.compiler
                            .ide_loop_hints(f, within.clone())
                            .into_iter()
                            .map(|(at, label, before)| (f, at, label, before)),
                    );
                    types.extend(a.compiler.ide_declared_type_labels(f, within.clone()));
                    consts.extend(a.compiler.ide_constant_type_labels(f, within.clone()));
                    calls.extend(a.compiler.ide_calls(f, within));
                }

                (types, consts, calls, expansions, loops, placement.clone())
            })
        else {
            return Ok(Vec::new());
        };

        let mut hints: Vec<(usize, InlayHint)> = Vec::new();
        let mut hint = |at: usize, label: String, kind, left, right, tooltip| {
            if at < first || at > last || at > text.len() || !text.is_char_boundary(at) {
                return;
            }

            if let Ok(position) = doc.index.position(text, at) {
                hints.push((
                    at,
                    InlayHint {
                        position,
                        label,
                        kind,
                        padding_left: left,
                        padding_right: right,
                        tooltip,
                        text_edit: None,
                    },
                ));
            }
        };
        let inferred = inferred_name_ends(&doc.ide_syntax().lexed.tokens, first..last);

        for (span, ty) in types {
            let Some((_, end)) = placement.to_doc_range(span) else {
                continue;
            };

            // `?` stands in for a type nothing could name: say nothing, not that.
            if ty.as_str() == "?" || end > text.len() || !inferred.contains(&(end as u32)) {
                continue;
            }

            // `t := Thing.{...}` and `p := cast(*u8) q` already say the type.
            let value = text[end..]
                .trim_start()
                .trim_start_matches([',', ':', '='])
                .trim_start();
            let value = value.split(['\n', ';']).next().unwrap_or("");

            if value.starts_with(ty.as_str()) || value.contains(&format!("cast({ty})")) {
                continue;
            }

            hint(
                end,
                format!(": {}", clip(&ty, HINT_CHARS)),
                Some(InlayHintKind::Type),
                false,
                false,
                None,
            );
        }

        // `NAME :: value` reads `NAME : T : value`: the type goes between the colons.
        let tokens = &doc.ide_syntax().lexed.tokens;
        let mut constant_hints: Vec<(usize, InlayHint)> = Vec::new();

        for (span, ty, full) in consts {
            let Some((_, end)) = placement.to_doc_range(span) else {
                continue;
            };
            let Some(colons) = tokens.iter().find(|t| t.span.start as usize >= end) else {
                continue;
            };

            if ty.as_str() == "?"
                || colons.tok != jaic::lexer::Tok::Punct(jaic::lexer::P::ColonColon)
                || colons.span.end != colons.span.start + 2
            {
                continue;
            }

            let at = colons.span.start as usize + 1;

            if at < first || at > last || !text.is_char_boundary(at) {
                continue;
            }

            let Ok(position) = doc.index.position(text, at) else {
                continue;
            };

            constant_hints.push((
                at,
                InlayHint {
                    position,
                    label: clip(&ty, HINT_CHARS),
                    kind: Some(InlayHintKind::Type),
                    padding_left: true,
                    padding_right: true,
                    tooltip: None,
                    text_edit: Some(TextEdit {
                        range: Range {
                            start: position,
                            end: position,
                        },
                        new_text: format!(" {full} "),
                    }),
                },
            ));
        }

        // The names and types of a `for` loop, placed so it reads `for v: T, i: s64: xs`.
        for (part, at, label, before) in loop_names {
            let Some(at) = placement.to_doc(part, at) else {
                continue;
            };

            hint(
                at,
                clip(&label, HINT_CHARS),
                Some(InlayHintKind::Type),
                false,
                before,
                None,
            );
        }

        for call in &calls {
            let signature = &call.signatures[call.active];
            let ambiguous = ambiguous_params(&signature.params);

            for arg in &call.args {
                let Some((s, e)) = placement.to_doc_range(arg.span) else {
                    continue;
                };

                if arg.named
                    || arg.variadic
                    || arg.spread
                    || arg.param_name.is_empty()
                    || e > text.len()
                {
                    continue;
                }

                let source = &text[s..e];

                if !literal(source)
                    || source == arg.param_name
                    || !ambiguous.get(arg.param).copied().unwrap_or(false)
                {
                    continue;
                }

                let tooltip = signature.params.get(arg.param).cloned();

                hint(
                    s,
                    format!("{}:", arg.param_name),
                    Some(InlayHintKind::Parameter),
                    false,
                    true,
                    tooltip,
                );
            }
        }

        for e in &expansions {
            if e.kind != IdeExpansionKind::Run || e.texts.len() != 1 || e.texts[0].is_empty() {
                continue;
            }

            let Some((start, end)) = placement.to_doc_range(e.span) else {
                continue;
            };
            let span = crate::analysis::Span::new(start, end);

            if span.end > text.len() {
                continue;
            }

            // `#run 3` needs no hint.
            let operand = text[span.start..span.end]
                .trim_start_matches(jaic::lexicon::spelled::RUN)
                .trim();

            if operand == e.texts[0] {
                continue;
            }

            // A value the editor could only fake is not shown as the code's result.
            let (label, tooltip) = if let Some((label, note)) = super::hovers::cut_short(&e.effects)
            {
                (format!("= ({label})"), note.to_string())
            } else if let Some(why) = super::hovers::needs_build(&e.effects) {
                (
                    format!("= (needs the build: {why})"),
                    super::hovers::needs_build_note(&why),
                )
            } else {
                let mut tooltip = format!("computed at compile time ({})", e.detail);

                for note in [
                    super::hovers::clock_note(&e.effects),
                    super::hovers::ran_note(&e.effects),
                ]
                .into_iter()
                .flatten()
                {
                    tooltip.push_str("\n\n");
                    tooltip.push_str(&note);
                }

                (format!("= {}", clip(&e.texts[0], HINT_CHARS)), tooltip)
            };

            hint(span.end, label, None, true, false, Some(tooltip));
        }

        hints.extend(constant_hints);
        hints.sort_by_key(|(at, _)| *at);
        Ok(hints.into_iter().map(|(_, h)| h).collect())
    }
}

/// `literal`, a value of the type named `ty`, written so that it keeps that type where an
/// untyped literal would take another one. `None` when it cannot be (an enum's value).
fn typed_literal(ty: &str, literal: String) -> Option<String> {
    match ty {
        "s64" | "float32" | "float" | "int" | "bool" | "string" | "Type" => Some(literal),
        "u8" | "u16" | "u32" | "u64" | "s8" | "s16" | "s32" | "float64" => {
            Some(format!("cast({ty}) {literal}"))
        }
        _ => None,
    }
}
