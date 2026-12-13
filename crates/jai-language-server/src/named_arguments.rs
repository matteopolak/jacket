//! Named arguments are another completion source, never a replacement for expression items.
use std::collections::BTreeMap;

use jaic::ide::IdeWhat;
use jaic::parser::ide_facts::{self, CallArgument, CallSite};
use jaic::source::FileId;

use crate::session::Document;
use crate::{CompletionItem, CompletionKind, DocumentUri, Session, analysis::Span};

struct Parameter {
    name: Option<String>,
    variadic: bool,
    detail: String,
    deprecated: bool,
}

struct Callable {
    params: Vec<Parameter>,
    eligible: Option<Vec<bool>>,
}

fn procedure(compiler: &jaic::sema::Compiler, id: jaic::sema::ProcId) -> Callable {
    let signature = compiler.ide_signature(id);
    let params = compiler
        .proc(id)
        .lit
        .header
        .params
        .iter()
        .enumerate()
        .map(|(i, p)| Parameter {
            name: p.name.map(|n| n.name.as_str().to_owned()),
            variadic: p.variadic,
            detail: signature.params.get(i).cloned().unwrap_or_default(),
            deprecated: p.deprecated.is_some(),
        })
        .collect();

    Callable {
        params,
        eligible: None,
    }
}

impl Callable {
    /// Mirror direct-call slot assignment for the actual declaration header.
    /// Missing parameters are intentional while editing; conflicting supplied arguments aren't.
    fn bindings(
        &self,
        args: &[CallArgument],
        active: usize,
        candidate: &str,
    ) -> Option<Vec<usize>> {
        let mut slots = vec![0u8; self.params.len()]; // 0 empty, 1 scalar/spread, 2 variadic list
        let mut next = 0;
        let mut bindings = Vec::with_capacity(args.len());

        for (i, arg) in args.iter().enumerate() {
            let name = if i == active {
                Some(candidate)
            } else {
                arg.name.map(jaic::intern::Sym::as_str)
            };

            if let Some(name) = name {
                let p = self
                    .params
                    .iter()
                    .position(|p| p.name.as_deref() == Some(name))?;

                if slots[p] != 0 {
                    return None;
                }

                slots[p] = if self.params[p].variadic && !arg.spread {
                    2
                } else {
                    1
                };
                bindings.push(p);
                next = p + usize::from(!self.params[p].variadic);
            } else {
                while next < slots.len() && slots[next] != 0 && !self.params[next].variadic {
                    next += 1;
                }

                if next == slots.len() {
                    return None;
                }

                if self.params[next].variadic && !arg.spread {
                    if slots[next] == 1 {
                        return None;
                    }

                    slots[next] = 2;
                    bindings.push(next);
                } else {
                    slots[next] = 1;
                    bindings.push(next);
                    next += 1;
                }
            }
        }

        Some(bindings)
    }
}

fn callback(
    compiler: &mut jaic::sema::Compiler,
    ty: jaic::types::TypeId,
    header: &jaic::sema::ProcTypeParams,
    ctx: &CallSite,
    facts: &[Option<(jaic::types::TypeId, bool)>],
) -> Option<Callable> {
    let jaic::types::TypeKind::Proc(signature) = compiler.ty.types.kind(ty) else {
        return None;
    };
    let signature = signature.clone();

    if header.names.len() != signature.params.len()
        || header.defaults.len() != signature.params.len()
    {
        return None;
    }

    let mut callable = Callable {
        params: signature
            .params
            .iter()
            .enumerate()
            .map(|(i, &ty)| {
                let name = header.names[i].map(|n| n.name.as_str().to_owned());
                let mut detail = format!(
                    "{}: {}",
                    name.as_deref().unwrap_or("_"),
                    compiler.ty.types.name(ty)
                );

                if let Some(default) = &header.defaults[i] {
                    detail.push_str(" = ");
                    detail.push_str(compiler.src.sources.snippet(default.span));
                }

                Parameter {
                    name,
                    variadic: signature.variadic == Some(i),
                    detail,
                    deprecated: false,
                }
            })
            .collect(),
        eligible: None,
    };

    callable.eligible = Some(
        callable
            .params
            .iter()
            .map(|param| {
                let Some(name) = &param.name else {
                    return false;
                };
                let Some(bindings) = callable.bindings(&ctx.args, ctx.active, name) else {
                    return false;
                };

                bindings.iter().enumerate().all(|(i, &slot)| {
                    let Some((from, constant)) = facts[i] else {
                        return true;
                    };
                    let mut to = signature.params[slot];

                    if callable.params[slot].variadic
                        && !ctx.args[i].spread
                        && let jaic::types::TypeKind::Array {
                            elem, ..
                        } = compiler.ty.types.kind(to)
                    {
                        to = *elem;
                    }

                    compiler.may_convert_argument(from, ctx.args[i].literal, constant, to)
                })
            })
            .collect(),
    );
    Some(callable)
}

/// `ctx` moved into the compiled text that holds the call, `None` when any of it lies in another
/// part of an edited file.
fn compiled(
    a: &crate::semantic::Analysis,
    path: &std::path::Path,
    ctx: &CallSite,
) -> Option<(FileId, CallSite)> {
    let (file, open) = a.at(path, ctx.open as usize)?;
    let to = |o: u32| o.wrapping_sub(ctx.open).wrapping_add(open);
    let values = ctx.args.iter().filter_map(|arg| arg.value);
    let spans = [ctx.callee, ctx.word].into_iter().chain(values);
    let ends = spans.flat_map(|s| [s.start, s.end]).chain([ctx.end]);

    for o in ends {
        if a.at(path, o as usize) != Some((file, to(o))) {
            return None;
        }
    }

    let span = |s: jaic::source::Span| jaic::source::Span {
        file,
        start: to(s.start),
        end: to(s.end),
    };
    let mut moved = ctx.clone();

    moved.callee = span(ctx.callee);
    moved.word = span(ctx.word);
    moved.open = open;
    moved.end = to(ctx.end);

    for arg in &mut moved.args {
        arg.value = arg.value.map(span);
    }

    Some((file, moved))
}

fn resolved(
    compiler: &mut jaic::sema::Compiler,
    file: FileId,
    ctx: &CallSite,
) -> Option<Vec<Callable>> {
    let ide = compiler.ed.facts()?;
    let selected = ide.calls().find(|call| {
        call.span.file == file
            && !call.ambiguous
            && call.span.start <= ctx.callee.start
            && call.span.end == ctx.end
    });
    let mut ids = if let Some(call) = selected {
        vec![call.chosen]
    } else if ctx.callee_is_name {
        ide.refs_at(file, ctx.callee.start)
            .iter()
            .flat_map(|r| match &r.what {
                IdeWhat::Procs(ids) => ids.clone(),
                _ => Vec::new(),
            })
            .collect()
    } else {
        Vec::new()
    };

    ids.sort_by_key(|p| p.0);
    ids.dedup();
    let facts: Vec<_> = ctx
        .args
        .iter()
        .enumerate()
        .map(|(i, arg)| {
            if i == ctx.active && !ctx.has_equals {
                return None;
            }

            let value = arg.value?;

            ide.expr(jaic::source::Span {
                file,
                ..value
            })
            .filter(|fact| !fact.conflicting)
            .map(|fact| (fact.ty, fact.constant))
        })
        .collect();

    if ids.is_empty() {
        let Some(target) = compiler.ide_call_target_at(file, ctx.open) else {
            return Some(Vec::new());
        };

        if let Some((ty, header)) = target.parameters {
            return Some(
                callback(compiler, ty, &header, ctx, &facts)
                    .into_iter()
                    .collect(),
            );
        }

        ids = target.procedures;
    }

    let mut result = Vec::new();

    for id in ids {
        // Invalid or unresolved headers aren't a source of invented completion signatures.
        if compiler.refresh_implicit_poly(id).is_err() {
            continue;
        }

        let mut callable = procedure(compiler, id);

        if !compiler.proc(id).is_poly {
            let Ok(signature) = compiler.signature(id, compiler.proc(id).span) else {
                continue;
            };

            callable.eligible = Some(
                callable
                    .params
                    .iter()
                    .map(|param| {
                        let Some(name) = &param.name else {
                            return false;
                        };
                        let Some(bindings) = callable.bindings(&ctx.args, ctx.active, name) else {
                            return false;
                        };

                        bindings.iter().enumerate().all(|(i, &slot)| {
                            let Some((from, constant)) = facts[i] else {
                                return true;
                            };
                            let header = &compiler.proc(id).lit.header;

                            if header.params[slot].baked {
                                return true;
                            }

                            let runtime_slot =
                                header.params[..slot].iter().filter(|p| !p.baked).count();
                            let Some(target) = signature.params.get(runtime_slot) else {
                                return false;
                            };
                            let mut to = target.ty;

                            if target.variadic
                                && !ctx.args[i].spread
                                && let jaic::types::TypeKind::Array {
                                    elem, ..
                                } = compiler.ty.types.kind(to)
                            {
                                to = *elem;
                            }

                            compiler.may_convert_argument(from, ctx.args[i].literal, constant, to)
                        })
                    })
                    .collect(),
            );
        }

        result.push(callable);
    }

    Some(result)
}

impl Session {
    pub(crate) fn named_argument_completions(
        &self,
        uri: &DocumentUri,
        byte: usize,
    ) -> Vec<CompletionItem> {
        let Ok(doc) = self.document(uri) else {
            return Vec::new();
        };
        let Some(ctx) = self.call_site(uri, doc, byte) else {
            return Vec::new();
        };
        let (start, end) = (ctx.word.start as usize, ctx.word.end as usize);
        let prefix = doc.text[start..byte].to_lowercase();
        let callables = self
            .with_semantic(uri, &doc.text, |a, path| {
                let (file, ctx) = compiled(a, path, &ctx)?;
                resolved(&mut a.compiler, file, &ctx)
            })
            .unwrap_or_default();
        let Ok(range) = doc.index.range(&doc.text, Span::new(start, end)) else {
            return Vec::new();
        };
        let mut items: BTreeMap<String, (CompletionItem, Vec<usize>)> = BTreeMap::new();
        let overloaded = callables.len() > 1;

        for (number, callable) in callables.iter().enumerate() {
            for (index, p) in callable.params.iter().enumerate() {
                let Some(name) = &p.name else {
                    continue;
                };

                if !name.to_lowercase().starts_with(&prefix)
                    || callable
                        .eligible
                        .as_ref()
                        .is_some_and(|flags| !flags[index])
                    || callable.bindings(&ctx.args, ctx.active, name).is_none()
                {
                    continue;
                }

                items
                    .entry(name.clone())
                    .or_insert_with(|| {
                        (
                            CompletionItem {
                                label: name.clone(),
                                kind: CompletionKind::Field,
                                detail: format!("parameter {}", p.detail),
                                insert_text: Some(if ctx.has_equals {
                                    name.clone()
                                } else {
                                    format!("{name} = ")
                                }),
                                replace: Some(range),
                                deprecated: p.deprecated,
                                ..CompletionItem::default()
                            },
                            Vec::new(),
                        )
                    })
                    .1
                    .push(number + 1);
            }
        }

        // With several overloads the list is their union; each parameter says which declare it.
        let items = items.into_values().map(|(mut item, declared)| {
            if overloaded {
                let numbers = declared
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");

                item.detail.push_str(&format!(
                    " (overload{} {numbers})",
                    if declared.len() > 1 {
                        "s"
                    } else {
                        ""
                    }
                ));
            }

            item
        });

        items.take(self.limits.completions).collect()
    }

    /// The call around `byte`, from the tokens of the document's analysis.
    fn call_site(&self, uri: &DocumentUri, doc: &Document, byte: usize) -> Option<CallSite> {
        let analysis = self.analysis_for(uri)?;

        ide_facts::call_at(
            &doc.text,
            &analysis.syntax_tokens,
            &analysis.lex_errors,
            Some(&doc.syntax().lexed),
            byte as u32,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use jaic::ide::IdeFacts;
    use jaic::sema::{Compiler, Options, VirtualFs};

    use super::*;

    #[test]
    fn incomplete_call_query_cannot_make_a_failed_body_executable() {
        let source = "Context :: struct { state: int; }\ncounter: int;\nf :: (option := false) #no_context {}\ndamaged :: () #no_context {\n    counter += 1;\n    f(op\n}\n#run damaged();\n";
        let byte = source.rfind("op\n").unwrap() as u32 + 2;
        let (tokens, _) = jaic::lexer::lex_ide(FileId(0), source);
        let ctx = ide_facts::call_at(source, &tokens, &[], None, byte).unwrap();
        let mut fs = VirtualFs::default();

        fs.insert("/named-safety/main.jai", source.as_bytes());
        let mut options = Options::host();

        options.runtime_support = false;
        options.stack_trace = false;
        let mut compiler = Compiler::new(options, Arc::new(fs));

        compiler
            .ed
            .record(IdeFacts::new(vec![jaic::ide::IdeRoot::under(
                "/named-safety/",
            )]));
        assert!(
            compiler
                .compile_program(Path::new("/named-safety/main.jai"))
                .is_err()
        );
        compiler.ide_check_all();
        let file = (0..compiler.src.sources.len() as u32)
            .map(FileId)
            .find(|&f| {
                compiler.src.sources.get(f).path.as_file()
                    == Some(Path::new("/named-safety/main.jai"))
            })
            .unwrap();
        let errors = compiler.ed.facts().unwrap().parse_errors.len();

        assert!(errors > 0);
        let procs = compiler.ide_callee_at(file, ctx.open);

        assert_eq!(procs.len(), 1);
        assert_eq!(compiler.proc(procs[0]).name.as_str(), "f");
        assert_eq!(
            &*compiler.src.sources.get(file).text,
            source,
            "metadata query must not rewrite program text"
        );
        assert_eq!(compiler.ed.facts().unwrap().parse_errors.len(), errors);
        assert!(
            compiler
                .compile_program(Path::new("/named-safety/main.jai"))
                .is_err(),
            "metadata query must retain the failed-body execution guard"
        );
    }
}
