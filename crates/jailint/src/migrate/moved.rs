//! The migrations for modules that moved, from `jaic::moved_modules`.
//!
//! An import of a moved module stops the compiler before it reads anything else, so these read
//! tokens: which of the table's modules the program imports, under which names, and then each use
//! of a declaration the table renames. The imports are rewritten before the first compile, which
//! makes the code with its new imports what the renames are checked against.
use std::collections::{BTreeMap, BTreeSet};

use jaic::lexer::{P, Tok, Token};
use jaic::moved_modules::{
    MOVED_DECLARATIONS, MovedDeclaration, MovedModule, Renamed, moved_module,
};

use super::{Answer, Detect, Migration, Source};

pub(super) const MOVED_MODULES: Migration = Migration {
    name: "moved-modules",
    summary: "an `#import` of a module that moved names the new one, and renamed or moved declarations follow",
    ambiguous: false,
    detect: Detect::Tokens(moved_modules),
};

/// An `#import "Name"` of a module in the table that the program does not have itself.
struct Import {
    row: &'static MovedModule,
    /// The token of the quoted name.
    at: usize,
    /// The name of `Alias :: #import`.
    alias: Option<String>,
    /// The module's declarations are also visible without a qualifier.
    open: bool,
}

fn is(token: Option<&Token>, punct: P) -> bool {
    token.is_some_and(|t| t.tok == Tok::Punct(punct))
}

fn ident(token: Option<&Token>) -> Option<&str> {
    match &token?.tok {
        Tok::Ident(name) => Some(name.as_str()),
        _ => None,
    }
}

/// An `#import "Name"` of any module.
struct Site {
    /// The name the quotes hold.
    name: String,
    /// The token of the quoted name.
    at: usize,
    alias: Option<String>,
    open: bool,
}

fn sites(source: &Source) -> Vec<Site> {
    let tokens = source.tokens;
    let before = |i: usize, n: usize| i.checked_sub(n).and_then(|at| tokens.get(at));

    tokens
        .iter()
        .enumerate()
        .filter(|(_, t)| t.tok.directive() == Some("import"))
        .filter_map(|(i, _)| {
            let name = tokens.get(i + 1)?;

            if !matches!(name.tok, Tok::Str(_)) {
                return None;
            }

            let quoted = source.slice(name.span.start as usize, name.span.end as usize);
            let name = quoted.strip_prefix('"')?.strip_suffix('"')?.to_string();
            let alias = is(before(i, 1), P::ColonColon)
                .then(|| ident(before(i, 2)))
                .flatten()
                .map(str::to_string);
            // `using`, or `using,except(...)`, before the alias in the same statement.
            let used = tokens[..i]
                .iter()
                .rev()
                .take_while(|t| !matches!(t.tok, Tok::Punct(P::Semi | P::LBrace | P::RBrace)))
                .any(|t| ident(Some(t)) == Some("using"));
            let open = alias.is_none()
                || used
                || tokens.windows(2).any(|w| {
                    ident(w.first()) == Some("using") && ident(w.get(1)) == alias.as_deref()
                });

            Some(Site {
                name,
                at: i + 1,
                alias,
                open,
            })
        })
        .collect()
}

fn imports(source: &Source) -> Vec<Import> {
    sites(source)
        .into_iter()
        .filter_map(|site| {
            let row = moved_module(&site.name)?;

            (!source.module_exists(row.from)).then_some(Import {
                row,
                at: site.at,
                alias: site.alias,
                open: site.open,
            })
        })
        .collect()
}

/// What the whole program imports and declares, read from its files before anything changed: a
/// declaration of a moved module is used in files that do not import it.
#[derive(Default)]
pub(super) struct Program {
    /// Each imported row by its old name.
    rows: BTreeMap<&'static str, Uses>,
    /// Names the program declares itself.
    declared: BTreeSet<String>,
    /// The moved declarations whose old module the program imports, by name.
    moved: BTreeMap<&'static str, MovedUses>,
    /// The moved declarations' names written bare.
    bare: BTreeSet<&'static str>,
    /// The moved declarations' names written after a `.`.
    qualified: BTreeSet<&'static str>,
}

struct MovedUses {
    row: &'static MovedDeclaration,
    aliases: BTreeSet<String>,
    open: bool,
}

struct Uses {
    row: &'static MovedModule,
    aliases: BTreeSet<String>,
    open: bool,
}

impl Program {
    /// Add one file.
    pub(super) fn read(&mut self, source: &Source) {
        for import in imports(source) {
            let uses = self.rows.entry(import.row.from).or_insert_with(|| Uses {
                row: import.row,
                aliases: BTreeSet::new(),
                open: false,
            });

            uses.aliases.extend(import.alias);
            uses.open |= import.open;
        }

        for site in sites(source) {
            for row in MOVED_DECLARATIONS.iter().filter(|r| r.from == site.name) {
                let uses = self.moved.entry(row.name).or_insert_with(|| MovedUses {
                    row,
                    aliases: BTreeSet::new(),
                    open: false,
                });

                uses.aliases.extend(site.alias.clone());
                uses.open |= site.open;
            }
        }

        for (i, token) in source.tokens.iter().enumerate() {
            if let Some(name) = ident(Some(token))
                && let Some(row) = MOVED_DECLARATIONS.iter().find(|r| r.name == name)
            {
                let after_dot = i
                    .checked_sub(1)
                    .is_some_and(|at| is(source.tokens.get(at), P::Dot));

                if after_dot {
                    self.qualified.insert(row.name);
                } else {
                    self.bare.insert(row.name);
                }
            }
        }

        for pair in source.tokens.windows(2) {
            if let Some(name) = ident(pair.first())
                && [P::ColonColon, P::ColonEq, P::Colon]
                    .iter()
                    .any(|&p| is(pair.get(1), p))
            {
                self.declared.insert(name.to_string());
            }
        }
    }
}

/// The new name of each import of a moved module.
pub(super) fn import_edits(source: &Source) -> Vec<Answer> {
    imports(source)
        .into_iter()
        .map(|import| {
            let span = source.tokens[import.at].span;

            Answer::Edit {
                start: span.start as usize,
                end: span.end as usize,
                text: format!("\"{}\"", import.row.to),
            }
        })
        .collect()
}

fn moved_modules(source: &Source) -> Vec<Answer> {
    let mut answers = import_edits(source);
    let tokens = source.tokens;

    for uses in source.program.rows.values() {
        for i in 0..tokens.len() {
            let Some(name) = ident(tokens.get(i)) else {
                continue;
            };
            let Some(renamed) = uses.row.renamed.iter().find(|r| r.from == name) else {
                continue;
            };

            let span = tokens[i].span;
            let (start, end) = (span.start as usize, span.end as usize);

            // `using,only(name)` lists the name alone.
            if uses.open && in_using_list(tokens, i) {
                answers.push(Answer::Edit {
                    start,
                    end,
                    text: renamed.to.to_string(),
                });
                continue;
            }

            match refers(source, &uses.aliases, uses.open, i, name) {
                Refers::No => continue,
                Refers::OwnToo => {
                    if is(tokens.get(i + 1), P::ColonColon) {
                        answers.push(Answer::Manual {
                            start,
                            end,
                            message: format!(
                                "`{name}` is declared here too, so no use of it was rewritten; `{}`'s is in `{}` now",
                                uses.row.from,
                                uses.row.to
                            ),
                        });
                    }

                    continue;
                }
                Refers::Yes => {}
            }

            answers.push(rename(tokens, i, renamed));
        }
    }

    for uses in source.program.moved.values() {
        answers.extend(moved_declaration(source, uses));
    }

    answers
}

/// A declaration that left a module that is still there: the module it went to is imported
/// beside the old one, and a use through the old module's alias loses the alias.
fn moved_declaration(source: &Source, uses: &MovedUses) -> Vec<Answer> {
    let MovedUses {
        row,
        aliases,
        open,
    } = uses;
    let program = source.program;
    let used = program.qualified.contains(row.name)
        || program.bare.contains(row.name) && !program.declared.contains(row.name);
    let mut answers = Vec::new();

    if !used {
        return answers;
    }

    let tokens = source.tokens;
    let sites = sites(source);

    if !sites.iter().any(|s| s.name == row.to) {
        answers.extend(
            sites
                .iter()
                .filter(|s| s.name == row.from)
                .take(1)
                .filter_map(|site| {
                    let semi = tokens[site.at..]
                        .iter()
                        .find(|t| t.tok == Tok::Punct(P::Semi))?;
                    let at = semi.span.end as usize;
                    let line = source.slice(0, at).rfind('\n').map_or(0, |n| n + 1);
                    let indent: String = source
                        .slice(line, at)
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .collect();

                    Some(Answer::Edit {
                        start: at,
                        end: at,
                        text: format!("\n{indent}#import \"{}\";", row.to),
                    })
                }),
        );
    }

    for i in 0..tokens.len() {
        if ident(tokens.get(i)) != Some(row.name)
            || !matches!(refers(source, aliases, *open, i, row.name), Refers::Yes)
            || !i
                .checked_sub(1)
                .is_some_and(|at| is(tokens.get(at), P::Dot))
        {
            continue;
        }

        answers.push(Answer::Edit {
            start: tokens[i - 2].span.start as usize,
            end: tokens[i].span.start as usize,
            text: String::new(),
        });
    }

    answers
}

/// Whether the identifier at `i` is in the list of a `using,only(...)` or `using,except(...)`.
fn in_using_list(tokens: &[Token], i: usize) -> bool {
    let mut before = tokens[..i].iter().rev();

    before
        .find(|t| !matches!(t.tok, Tok::Ident(_) | Tok::Punct(P::Comma)))
        .is_some_and(|open| open.tok == Tok::Punct(P::LParen))
        && matches!(ident(before.next()), Some("only" | "except"))
        && is(before.next(), P::Comma)
        && ident(before.next()) == Some("using")
}

enum Refers {
    /// The token names the moved module's declaration.
    Yes,
    No,
    /// It could, but the program declares the name too.
    OwnToo,
}

/// Whether the identifier at `i` can only mean what the moved module declared.
fn refers(source: &Source, aliases: &BTreeSet<String>, open: bool, i: usize, name: &str) -> Refers {
    let tokens = source.tokens;
    let previous = i.checked_sub(1).and_then(|at| tokens.get(at));
    let next = tokens.get(i + 1);

    if is(previous, P::Dot) {
        let qualifier = i.checked_sub(2).and_then(|at| ident(tokens.get(at)));

        return if qualifier.is_some_and(|q| aliases.contains(q)) {
            Refers::Yes
        } else {
            Refers::No
        };
    }

    if !open {
        return Refers::No;
    }

    if source.program.declared.contains(name) {
        return Refers::OwnToo;
    }

    // `f(release = 1)` names a parameter.
    let named = is(next, P::Eq) && (is(previous, P::LParen) || is(previous, P::Comma));

    if named {
        Refers::No
    } else {
        Refers::Yes
    }
}

fn rename(tokens: &[Token], i: usize, renamed: &Renamed) -> Answer {
    let span = tokens[i].span;
    let start = span.start as usize;

    let Some(argument) = renamed.first_argument else {
        return Answer::Edit {
            start,
            end: span.end as usize,
            text: renamed.to.to_string(),
        };
    };

    match tokens.get(i + 1) {
        Some(paren) if paren.tok == Tok::Punct(P::LParen) => Answer::Edit {
            start,
            end: paren.span.end as usize,
            text: format!("{}({argument}, ", renamed.to),
        },
        _ => Answer::Manual {
            start,
            end: span.end as usize,
            message: format!(
                "`{}` is `{}({argument}, ...)` now, which only a call can say",
                renamed.from, renamed.to
            ),
        },
    }
}
