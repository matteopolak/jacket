//! The migrations of the backtick forms of macros: `` `return ``, `` `defer ``,
//! `` `push_context,defer_pop ``, `` `name `` and a `for_expansion`'s `` `it := x ``.
use jaic::lexer::{P, Tok, Token};

use super::super::{Answer, Detect, Migration, Source};

/// `` `return `` in a macro became `return,invoker`.
pub(super) const BACKTICK_RETURN: Migration = Migration {
    name: "backtick-return",
    summary: "a macro's `` `return x; `` is `return,invoker x;`",
    ambiguous: false,
    detect: Detect::Tokens(backtick_return),
};

/// The backtick and the keyword are one construct, so the two tokens become `return,invoker`.
/// Both spellings mean the same, which makes every occurrence safe to rewrite.
fn backtick_return(source: &Source) -> Vec<Answer> {
    let tokens = source.tokens;

    (0..tokens.len().saturating_sub(1))
        .filter(|&i| tokens[i].tok == Tok::Punct(P::Backtick) && is_word(&tokens[i + 1], "return"))
        .filter(|&i| !is_flag_comma(tokens, i + 2, "invoker"))
        .map(|i| Answer::Edit {
            start: tokens[i].span.start as usize,
            end: tokens[i + 1].span.end as usize,
            text: "return,invoker".into(),
        })
        .collect()
}

/// `` `defer `` in a macro became `defer,scope(caller)` with the caller's scope as a parameter.
pub(super) const BACKTICK_DEFER: Migration = Migration {
    name: "backtick-defer",
    summary: "a macro's `` `defer s; `` is `defer,scope(caller) s;`, with a `caller := #scope_caller` parameter",
    ambiguous: false,
    detect: Detect::Tokens(backtick_defer),
};

/// The deferred statement runs in the caller's scope either way; the macro gains the parameter
/// that names that scope.
fn backtick_defer(source: &Source) -> Vec<Answer> {
    let tokens = source.tokens;
    let sites = (0..tokens.len().saturating_sub(1))
        .filter(|&i| tokens[i].tok == Tok::Punct(P::Backtick) && is_word(&tokens[i + 1], "defer"))
        .map(|i| Site {
            at: i,
            end: i + 1,
            head: "defer,scope(",
            tail: ")",
        });

    through_caller_scope(source, sites)
}

/// `` `push_context,defer_pop `` in a macro became `push_context,defer_pop(caller)`.
pub(super) const BACKTICK_PUSH_CONTEXT: Migration = Migration {
    name: "backtick-push-context",
    summary: "a macro's `` `push_context,defer_pop c; `` is `push_context,defer_pop(caller) c;`, with a `caller := #scope_caller` parameter",
    ambiguous: false,
    detect: Detect::Tokens(backtick_push_context),
};

/// The context stays pushed until the end of the caller's scope either way. A bare
/// `` `push_context,defer_pop; `` pushes a copy of the current context, which is
/// `push_context,defer_pop(caller) context;`.
fn backtick_push_context(source: &Source) -> Vec<Answer> {
    let tokens = source.tokens;
    let sites = (0..tokens.len().saturating_sub(3))
        .filter(|&i| {
            tokens[i].tok == Tok::Punct(P::Backtick)
                && is_word(&tokens[i + 1], "push_context")
                && is_flag_comma(tokens, i + 2, "defer_pop")
        })
        .map(|i| {
            let tail = match tokens.get(i + 4) {
                Some(t) if t.tok == Tok::Punct(P::Semi) => ") context",
                // A parenthesized context right after would read as the scope.
                Some(t) if t.span.start == tokens[i + 3].span.end => ") ",
                _ => ")",
            };

            Site {
                at: i,
                end: i + 3,
                head: "push_context,defer_pop(",
                tail,
            }
        });

    through_caller_scope(source, sites)
}

/// `` `name `` in a macro became `caller.name`.
pub(super) const BACKTICK_NAME: Migration = Migration {
    name: "backtick-name",
    summary: "a macro's `` `name `` is `caller.name`, with a `caller := #scope_caller` parameter",
    ambiguous: false,
    detect: Detect::Tokens(backtick_name),
};

/// A name read or assigned in the caller. A backtick that declares (`` `x := 1 ``, `` for `it: xs ``)
/// has no replacement and stays, and so does a name that a `for_expansion` declares, which
/// `backtick-for-expansion` turns into a local.
fn backtick_name(source: &Source) -> Vec<Answer> {
    let tokens = source.tokens;
    let procedures = procedures(tokens);
    let of_a_loop = |i: usize| {
        innermost(&procedures, i)
            .filter(|p| is_for_expansion(tokens, p))
            .is_some_and(|p| {
                for_expansion_declarations(tokens, &procedures, p)
                    .iter()
                    .any(|(_, n)| is_word(&tokens[i + 1], n))
            })
    };
    let sites = (0..tokens.len().saturating_sub(1))
        .filter(|&i| {
            tokens[i].tok == Tok::Punct(P::Backtick)
                && matches!(&tokens[i + 1].tok, Tok::Ident(n)
                    if !matches!(n.as_str(), "return" | "defer" | "push_context"))
                && tokens[i].span.end == tokens[i + 1].span.start
                && !declares(tokens, i + 1)
                && !of_a_loop(i)
        })
        .map(|i| Site {
            at: i,
            end: i,
            head: "",
            tail: ".",
        });

    through_caller_scope(source, sites)
}

/// A backtick form to rewrite: the tokens `at..=end` become `head`, the name of the macro's
/// `Scope` parameter, then `tail`.
struct Site {
    at: usize,
    end: usize,
    head: &'static str,
    tail: &'static str,
}

fn is_word(token: &Token, word: &str) -> bool {
    matches!(&token.tok, Tok::Ident(n) if n.as_str() == word)
}

/// Whether `,word` stands at token `i`.
fn is_flag_comma(tokens: &[Token], i: usize, word: &str) -> bool {
    tokens.get(i).is_some_and(|t| t.tok == Tok::Punct(P::Comma))
        && tokens.get(i + 1).is_some_and(|t| is_word(t, word))
}

/// Whether the backtick before `name` declares it: a `:`, `:=` or `::` follows at the statement's
/// top level, before its `;` or block. A declaration is not inside parentheses, so a closing
/// one that opens before `name` ends the search.
fn declares(tokens: &[Token], name: usize) -> bool {
    let mut depth = 0usize;

    for t in &tokens[name..] {
        match t.tok {
            Tok::Punct(P::LParen | P::LBracket) => depth += 1,
            Tok::Punct(P::RParen | P::RBracket) if depth == 0 => return false,
            Tok::Punct(P::RParen | P::RBracket) => depth -= 1,
            Tok::Punct(P::Semi | P::LBrace | P::RBrace | P::DotBrace) if depth == 0 => {
                return false;
            }
            Tok::Punct(P::Colon | P::ColonEq | P::ColonColon) if depth == 0 => return true,
            _ => {}
        }
    }

    false
}

/// A procedure `name :: (parameters) ... { body }`.
struct Procedure {
    name: usize,
    /// The parameter list's `(` and `)`.
    open: usize,
    close: usize,
    /// The body's `{` and `}`.
    body: (usize, usize),
    expand: bool,
}

/// The procedures of a file, found from their closing braces.
fn procedures(tokens: &[Token]) -> Vec<Procedure> {
    let mut braces: Vec<usize> = Vec::new();
    let mut found = Vec::new();

    for (i, t) in tokens.iter().enumerate() {
        match t.tok {
            Tok::Punct(P::LBrace | P::DotBrace) => braces.push(i),
            Tok::Punct(P::RBrace) => {
                if let Some(open) = braces.pop()
                    && let Some(p) = procedure_before(tokens, open, i)
                {
                    found.push(p);
                }
            }
            _ => {}
        }
    }

    found
}

/// The header that ends at the `{` at `brace`, scanning back to its `name ::`.
fn procedure_before(tokens: &[Token], brace: usize, end: usize) -> Option<Procedure> {
    let mut depth = 0usize;
    let mut closers: Vec<usize> = Vec::new();
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut expand = false;

    let mut j = brace;

    while j > 0 {
        j -= 1;

        match &tokens[j].tok {
            // A `#modify { ... }` block between the header and the body is part of the header.
            Tok::Punct(P::RBrace) if depth == 0 => {
                let mut nested = 0usize;
                let open = (0..=j).rev().find(|&k| match tokens[k].tok {
                    Tok::Punct(P::RBrace) => {
                        nested += 1;
                        false
                    }
                    Tok::Punct(P::LBrace | P::DotBrace) => {
                        nested -= 1;
                        nested == 0
                    }
                    _ => false,
                })?;

                if open == 0 || tokens[open - 1].tok.directive() != Some("modify") {
                    return None;
                }

                j = open - 1;
            }
            Tok::Punct(P::RParen) => {
                if depth == 0 {
                    closers.push(j);
                }

                depth += 1;
            }
            Tok::Punct(P::LParen) => {
                depth = depth.checked_sub(1)?;

                if depth == 0 {
                    groups.push((j, closers.pop()?));
                }
            }
            _ if depth > 0 => {}
            Tok::Punct(P::Semi | P::LBrace | P::RBrace | P::DotBrace) => return None,
            Tok::Directive(d) if d.as_str() == "expand" => expand = true,
            Tok::Punct(P::ColonColon) => {
                let name = j
                    .checked_sub(1)
                    .filter(|&n| matches!(tokens[n].tok, Tok::Ident(_)))?;
                let &(open, close) = groups.iter().find(|(open, _)| *open == j + 1)?;

                return Some(Procedure {
                    name,
                    open,
                    close,
                    body: (brace, end),
                    expand,
                });
            }
            _ => {}
        }
    }

    None
}

/// The name of a macro's `Scope` parameter and, when it has none yet, the edit that adds one.
/// The edit is the same for every site of the macro, so the planner keeps one of them.
fn scope_parameter(tokens: &[Token], p: &Procedure) -> Result<(String, Option<Answer>), String> {
    let params = &tokens[p.open + 1..p.close];
    let mut depth = 0usize;

    for (k, t) in params.iter().enumerate() {
        match t.tok {
            Tok::Punct(P::LParen | P::LBracket | P::LBrace | P::DotBrace) => depth += 1,
            Tok::Punct(P::RParen | P::RBracket | P::RBrace) => depth = depth.saturating_sub(1),
            Tok::Punct(P::DotDot) if depth == 0 => {
                return Err("it has a variadic parameter, so a parameter cannot follow it".into());
            }
            Tok::Punct(P::ColonEq)
                if depth == 0
                    && k > 0
                    && params.get(k + 1).and_then(|n| n.tok.directive())
                        == Some("scope_caller") =>
            {
                if let Tok::Ident(name) = &params[k - 1].tok {
                    return Ok((name.as_str().to_string(), None));
                }
            }
            _ => {}
        }
    }

    let taken = |name: &str| {
        tokens[p.name..=p.body.1]
            .iter()
            .any(|t| matches!(&t.tok, Tok::Ident(n) if n.as_str() == name))
    };
    // Each token takes at most one candidate, so one more candidate than tokens always leaves one free.
    let name = ["caller".to_string(), "caller_scope".to_string()]
        .into_iter()
        .chain((2..=p.body.1 - p.name + 3).map(|k| format!("caller_scope_{k}")))
        .find(|n| !taken(n))
        .expect("more candidate names than macro tokens");
    let separator = match params.last() {
        None => "",
        Some(t) if t.tok == Tok::Punct(P::Comma) => " ",
        Some(_) => ", ",
    };
    let at = tokens[p.close].span.start as usize;

    Ok((
        name.clone(),
        Some(Answer::Edit {
            start: at,
            end: at,
            text: format!("{separator}{name} := #scope_caller"),
        }),
    ))
}

/// Rewrite each site to name the caller's scope through its macro's `Scope` parameter, adding
/// the parameter when the macro has none. A site outside an `#expand` procedure is left alone;
/// `for_expansion`, which the compiler calls with a fixed parameter list, gets a note.
fn through_caller_scope(source: &Source, sites: impl Iterator<Item = Site>) -> Vec<Answer> {
    let tokens = source.tokens;
    let procedures = procedures(tokens);
    let mut answers = Vec::new();
    let mut noted: Vec<usize> = Vec::new();
    let mut note = |answers: &mut Vec<Answer>, p: &Procedure, message: String| {
        if !noted.contains(&p.name) {
            noted.push(p.name);
            answers.push(Answer::Manual {
                start: tokens[p.name].span.start as usize,
                end: tokens[p.name].span.end as usize,
                message,
            });
        }
    };

    for site in sites {
        let Some(p) = procedures
            .iter()
            .filter(|p| p.body.0 < site.at && site.at < p.body.1)
            .min_by_key(|p| p.body.1 - p.body.0)
            .filter(|p| p.expand)
        else {
            continue;
        };

        if is_word(&tokens[p.name], "for_expansion") {
            let message = "`for_expansion` is called with a fixed parameter list, so it cannot take a `caller := #scope_caller` parameter: declare the names with `#scope_bind` in its `iterators` scope instead";

            note(&mut answers, p, message.into());

            continue;
        }

        match scope_parameter(tokens, p) {
            Ok((scope, parameter)) => {
                answers.push(Answer::Edit {
                    start: tokens[site.at].span.start as usize,
                    end: tokens[site.end].span.end as usize,
                    text: format!("{}{scope}{}", site.head, site.tail),
                });
                answers.extend(parameter);
            }
            Err(why) => {
                let message = format!(
                    "this macro reads the caller's names with backticks, but {why}: take the scope in another macro"
                );

                note(&mut answers, p, message);
            }
        }
    }

    answers
}

/// A `for_expansion` that declares `it` and `it_index` in the caller with backticks now binds
/// them in a `Scope`.
pub(super) const BACKTICK_FOR_EXPANSION: Migration = Migration {
    name: "backtick-for-expansion",
    summary: "a `for_expansion` that declares `` `it := x; `` and inserts its body takes `iterators: Scope, body_scope: Scope` and binds the names with `#scope_bind`",
    ambiguous: false,
    detect: Detect::Tokens(backtick_for_expansion),
};

/// The names a `for_expansion` declares with backticks become ordinary locals; they are bound in
/// `iterators` right before the body is inserted into `body_scope`. That needs each name to have
/// one declaration in a block around every insertion, which is how an iterator is written; a
/// name declared in an `if` branch has no single declaration to bind, and gets a note.
fn backtick_for_expansion(source: &Source) -> Vec<Answer> {
    let tokens = source.tokens;
    let procedures = procedures(tokens);
    let blocks = brace_pairs(tokens);
    let mut answers = Vec::new();

    for p in procedures.iter().filter(|p| is_for_expansion(tokens, p)) {
        let declared = for_expansion_declarations(tokens, &procedures, p);

        if declared.is_empty() || takes_scopes(tokens, p) {
            continue;
        }

        match for_expansion_edits(source, &procedures, &blocks, p, &declared) {
            Ok(edits) => answers.extend(edits),
            Err(why) => answers.push(Answer::Manual {
                start: tokens[p.name].span.start as usize,
                end: tokens[p.name].span.end as usize,
                message: format!(
                    "this `for_expansion` declares names in the caller with backticks, but {why}: declare them as locals, bind them with `#scope_bind(iterators)(...)` and insert the body with `#insert,scope(body_scope)`"
                ),
            }),
        }
    }

    answers
}

fn is_for_expansion(tokens: &[Token], p: &Procedure) -> bool {
    p.expand && is_word(&tokens[p.name], "for_expansion")
}

/// Whether the parameters already include a `Scope`.
fn takes_scopes(tokens: &[Token], p: &Procedure) -> bool {
    tokens[p.open..p.close]
        .windows(2)
        .any(|w| w[0].tok == Tok::Punct(P::Colon) && is_word(&w[1], "Scope"))
}

/// The procedure whose body holds token `at` and no other procedure's does.
fn innermost(procedures: &[Procedure], at: usize) -> Option<&Procedure> {
    procedures
        .iter()
        .filter(|p| p.body.0 < at && at < p.body.1)
        .min_by_key(|p| p.body.1 - p.body.0)
}

/// The backtick declarations of `p`'s own body: the backtick's token and the name's.
fn for_expansion_declarations(
    tokens: &[Token],
    procedures: &[Procedure],
    p: &Procedure,
) -> Vec<(usize, String)> {
    (p.body.0 + 1..p.body.1)
        .filter(|&i| {
            tokens[i].tok == Tok::Punct(P::Backtick)
                && matches!(tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Ident(_)))
                && matches!(
                    tokens.get(i + 2).map(|t| &t.tok),
                    Some(Tok::Punct(P::Colon | P::ColonEq | P::ColonColon))
                )
                && innermost(procedures, i).is_some_and(|q| q.name == p.name)
        })
        .filter_map(|i| match &tokens[i + 1].tok {
            Tok::Ident(n) => Some((i, n.as_str().to_string())),
            _ => None,
        })
        .collect()
}

/// Every `{ }` pair of the file, as token indices, innermost last for a nested one.
fn brace_pairs(tokens: &[Token]) -> Vec<(usize, usize)> {
    let mut open: Vec<usize> = Vec::new();
    let mut pairs = Vec::new();

    for (i, t) in tokens.iter().enumerate() {
        match t.tok {
            Tok::Punct(P::LBrace | P::DotBrace) => open.push(i),
            Tok::Punct(P::RBrace) => {
                if let Some(o) = open.pop() {
                    pairs.push((o, i));
                }
            }
            _ => {}
        }
    }

    pairs
}

/// The `{ }` pair around token `at` that encloses the least.
fn enclosing_block(blocks: &[(usize, usize)], at: usize) -> Option<(usize, usize)> {
    blocks
        .iter()
        .filter(|(o, c)| *o < at && at < *c)
        .min_by_key(|(o, c)| c - o)
        .copied()
}

/// The edits that move `p`'s declared names into scopes, or what stops them.
fn for_expansion_edits(
    source: &Source,
    procedures: &[Procedure],
    blocks: &[(usize, usize)],
    p: &Procedure,
    declared: &[(usize, String)],
) -> Result<Vec<Answer>, String> {
    let tokens = source.tokens;
    let params = &tokens[p.open + 1..p.close];
    let declaring = (p.body.0 + 1..p.body.1)
        .filter(|&i| {
            tokens[i].tok == Tok::Punct(P::Backtick)
                && matches!(tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Ident(_)))
                && declares(tokens, i + 1)
                && innermost(procedures, i).is_some_and(|q| q.name == p.name)
        })
        .count();

    if declaring != declared.len() {
        return Err("it declares several names in one statement (`` `a, `b := f(); ``)".into());
    }

    if params.iter().any(|t| t.tok == Tok::Punct(P::DotDot)) {
        return Err("it has a variadic parameter, so a parameter cannot follow it".into());
    }

    let code = params
        .windows(3)
        .find(|w| w[1].tok == Tok::Punct(P::Colon) && is_word(&w[2], "Code"))
        .and_then(|w| match &w[0].tok {
            Tok::Ident(n) => Some(n.as_str().to_string()),
            _ => None,
        })
        .ok_or("it has no `Code` parameter")?;
    // The `#insert` statements of the body: `#insert body;` or `#insert(remove = x) body;`.
    let inserts: Vec<usize> = (p.body.0 + 1..p.body.1)
        .filter(|&i| tokens[i].tok.directive() == Some("insert"))
        .filter(|&i| innermost(procedures, i).is_some_and(|q| q.name == p.name))
        .filter(|&i| {
            let mut k = i + 1;

            if tokens
                .get(k)
                .is_some_and(|t| t.tok == Tok::Punct(P::LParen))
            {
                let mut depth = 0usize;

                while let Some(t) = tokens.get(k) {
                    match t.tok {
                        Tok::Punct(P::LParen) => depth += 1,
                        Tok::Punct(P::RParen) => {
                            depth -= 1;

                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }

                    k += 1;
                }

                k += 1;
            }

            tokens.get(k).is_some_and(|t| is_word(t, &code))
        })
        .collect();

    if inserts.is_empty() {
        return Err(format!("it does not insert `{code}` as a statement"));
    }

    let mut names: Vec<String> = Vec::new();

    for (at, name) in declared {
        let around = enclosing_block(blocks, *at).ok_or("a declaration is not in a block")?;

        if names.contains(name)
            || !inserts
                .iter()
                .all(|&i| around.0 < i && i < around.1 && *at < i)
        {
            return Err(format!(
                "`{name}` is declared more than once or in a block that does not hold every insertion"
            ));
        }

        names.push(name.clone());
    }

    let mut answers = Vec::new();
    let separator = match params.last() {
        None => "",
        Some(t) if t.tok == Tok::Punct(P::Comma) => " ",
        Some(_) => ", ",
    };
    let close = tokens[p.close].span.start as usize;

    answers.push(Answer::Edit {
        start: close,
        end: close,
        text: format!("{separator}iterators: Scope, body_scope: Scope"),
    });

    // Every backtick on one of the names goes: it is a local of the macro now.
    for i in p.body.0 + 1..p.body.1 {
        if tokens[i].tok == Tok::Punct(P::Backtick)
            && matches!(tokens.get(i + 1).map(|t| &t.tok), Some(Tok::Ident(n)) if names.iter().any(|x| x == n.as_str()))
            && innermost(procedures, i).is_some_and(|q| q.name == p.name)
        {
            answers.push(Answer::Edit {
                start: tokens[i].span.start as usize,
                end: tokens[i].span.end as usize,
                text: String::new(),
            });
        }
    }

    for &i in &inserts {
        let start = tokens[i].span.start as usize;
        let line = source.text[..start].rfind('\n').map_or(0, |n| n + 1);
        let indent = &source.text[line..start];

        if !indent.chars().all(char::is_whitespace) {
            return Err("an insertion shares its line with other code".into());
        }

        answers.push(Answer::Edit {
            start,
            end: tokens[i].span.end as usize,
            text: format!(
                "#scope_bind(iterators)({});\n{indent}#insert,scope(body_scope)",
                names.join(", ")
            ),
        });
    }

    Ok(answers)
}
