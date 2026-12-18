//! A `#run` that started programs is not run again by a check that changed nothing it could
//! have read: its values, and what it did, are kept from the check that ran it.
//!
//! What a run could have read is found from the text: the run's own tokens, and every top-level
//! declaration of the program's own files that its names reach, as far as names lead from one
//! declaration to the next, with the declarations that have no name (directives, `#if`) always
//! counted. Comments and spacing are not tokens, so an edit of them leaves the print as it was,
//! and so does a declaration no name of the run leads to. A run whose names are read in a way
//! the text does not show (code a metaprogram builds) has a print that misses that, so a run is
//! only kept when it answered with plain values and printed nothing.
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::ide::Recorder;
use crate::ide::meta::IdeEffects;
use crate::sema::unit_cache::{RunSnapshot, StoredValue};
use crate::sema::{Compiler, Value};
use crate::source::{FileId, Span};

/// A top-level declaration of one file: the name it declares, the names its tokens mention, and
/// a print of the tokens.
struct Item {
    name: Option<String>,
    mentions: Vec<String>,
    print: u64,
}

/// The tokens of `text` as the source text of each one, `None` where the text does not lex.
fn token_texts(text: &str) -> Option<Vec<String>> {
    let tokens = crate::lexer::lex(FileId(0), text).ok()?;

    Some(
        tokens
            .iter()
            .filter(|t| !matches!(t.tok, crate::lexer::Tok::Eof))
            .filter_map(|t| text.get(t.span.start as usize..t.span.end as usize))
            .map(str::to_owned)
            .collect(),
    )
}

fn is_name(token: &str) -> bool {
    token
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_')
}

fn print_of(tokens: &[String]) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();

    tokens.hash(&mut hasher);
    hasher.finish()
}

/// The top-level declarations of a file's tokens.
fn items(tokens: &[String]) -> Vec<Item> {
    let mut items = Vec::new();
    let mut start = 0;
    let mut depth = 0_i32;

    for (at, token) in tokens.iter().enumerate() {
        match token.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }

        let next = tokens.get(at + 1).map(String::as_str);
        let ends =
            depth <= 0 && (token == ";" || (token == "}" && !matches!(next, Some(";" | "else"))));

        if ends || at + 1 == tokens.len() {
            let own = &tokens[start..=at];
            let name = match own {
                [name, mark, ..] if is_name(name) && matches!(mark.as_str(), "::" | ":=" | ":") => {
                    Some(name.clone())
                }
                _ => None,
            };

            items.push(Item {
                name,
                mentions: own.iter().filter(|t| is_name(t)).cloned().collect(),
                print: print_of(own),
            });
            start = at + 1;
            depth = 0;
        }
    }

    items
}

impl Compiler {
    /// The key of the run at `span`, and the print of what it could have read.
    fn ide_run_print(&self, span: Span) -> Option<(String, u64)> {
        let sources = &self.src.sources;
        let file = sources.get(span.file);
        let text = file.text.get(span.start as usize..span.end as usize)?;
        let run = token_texts(text)?;
        let library = self.options.stdlib_root();
        let mut declarations: Vec<Item> = Vec::new();

        for index in 0..sources.len() {
            let source = sources.get(FileId(index as u32));
            let own = source.path.to_path();

            if library.is_some_and(|root| own.starts_with(root)) {
                continue;
            }

            declarations.extend(items(&token_texts(&source.text)?));
        }

        let mut known: crate::fxhash::HashSet<&str> = run
            .iter()
            .filter(|t| is_name(t))
            .map(String::as_str)
            .collect();
        let mut taken = vec![false; declarations.len()];
        let mut changed = true;

        for (at, item) in declarations.iter().enumerate() {
            if item.name.is_none() {
                taken[at] = true;
                known.extend(item.mentions.iter().map(String::as_str));
            }
        }

        while changed {
            changed = false;

            for (at, item) in declarations.iter().enumerate() {
                let reached = item.name.as_deref().is_some_and(|n| known.contains(n));

                if reached && !taken[at] {
                    taken[at] = true;
                    changed = true;
                    known.extend(item.mentions.iter().map(String::as_str));
                }
            }
        }

        let mut hasher = std::hash::DefaultHasher::new();

        print_of(&run).hash(&mut hasher);

        for (item, taken) in declarations.iter().zip(&taken) {
            if *taken {
                item.print.hash(&mut hasher);
            }
        }

        let key = format!(
            "{}\0{}\0{}",
            file.path.to_path().display(),
            print_of(&run),
            self.ct.interp.host.spawns_processes()
        );

        Some((key, hasher.finish()))
    }

    /// What the run at `span`, which gives `count` values, answered when an earlier check ran
    /// it, if nothing it could have read changed since.
    pub(crate) fn ide_run_snapshot(
        &mut self,
        span: Span,
        count: usize,
    ) -> Option<Arc<RunSnapshot>> {
        if !self.ed.is_live()
            || self.ed.type_probe
            || self.ed.refuse_untrusted(span)
            || !self.ct.interp.host.spawns_processes()
        {
            return None;
        }

        let cache = self.options.unit_cache.clone()?;
        let (key, print) = self.ide_run_print(span)?;
        let kept = cache.snapshot(&key)?;

        if kept.depends != print || kept.values.len() != count {
            return None;
        }

        self.ed.replayed = Some(IdeEffects {
            clock_at: kept.clock_at,
            ran: kept.ran.clone(),
            ..IdeEffects::default()
        });
        Some(kept)
    }

    /// Keeps what the run at `span` answered, when it started a program and nothing else about
    /// it keeps it from being answered again.
    pub(crate) fn ide_keep_snapshot(
        &mut self,
        span: Span,
        values: &[Value],
        before: crate::interp::Effects,
        printed_at: usize,
    ) {
        let after = self.ct.interp.host.effects();

        if !self.ed.is_live()
            || self.ed.type_probe
            || !self.ct.interp.host.spawns_processes()
            || after.spawned == before.spawned
            || after.timed_out != before.timed_out
            || after.capped != before.capped
            || after.process != before.process
            || after.environment != before.environment
            || !self.ide_output_since(printed_at).is_empty()
        {
            return;
        }

        let Some(cache) = self.options.unit_cache.clone() else {
            return;
        };
        let Some(stored) = values
            .iter()
            .map(StoredValue::of_value)
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let Some((key, depends)) = self.ide_run_print(span) else {
            return;
        };
        let effects = IdeEffects::between(before, after, self.ct.interp.host.last_command());

        cache.put_snapshot(
            key,
            RunSnapshot {
                depends,
                values: stored,
                ran: effects.ran,
                clock_at: effects.clock_at,
            },
        );
    }
}
