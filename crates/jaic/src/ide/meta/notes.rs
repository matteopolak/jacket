//! Noting calls, macros and keyword calls for editors.
use super::text::{Argument, dedent, substitute};
use super::{IdeArg, IdeCall, IdeExpansionKind, MAX_CALLS};
use crate::ast;
use crate::fxhash::HashMap;
use crate::ide::Recorder;
use crate::ide::facts::LoopHint;
use crate::ide::{IdeRef, IdeWhat};
use crate::intern::Sym;
use crate::sema::calls::{CallArg, Slot};
use crate::sema::lower::Operand;
use crate::sema::value::ProcId;
use crate::sema::{Compiler, Value};
use crate::source::FileId;
use crate::source::Span;
use crate::types::TypeId;

impl Compiler {
    /// A call at `span` expanded the macro `proc`: record its body with the arguments
    /// substituted for the parameters.
    pub(crate) fn ide_note_macro(
        &mut self,
        proc: ProcId,
        slots: &[Slot],
        args: &[CallArg],
        body: &ast::Block,
        span: Span,
    ) {
        if !self.ide_wants_file(span.file) {
            return;
        }

        let header = self.proc(proc).lit.header.clone();
        let mut subst: HashMap<Sym, Argument> = HashMap::default();

        for (i, param) in header.params.iter().enumerate() {
            let Some(name) = param.name else {
                continue;
            };
            let is_code = self.param_is_code(proc, param);
            let arg_text = |a: usize| -> (String, bool) {
                let arg = &args[a];

                if let Some(Operand::Const {
                    value: Value::Code(c),
                    ..
                }) = &arg.op
                {
                    return (self.ide_code_text(*c), false);
                }

                match &arg.expr {
                    Some(ast::Expr {
                        kind: ast::ExprKind::Code(body, _),
                        ..
                    }) => match &**body {
                        ast::CodeBody::Expr(e) | ast::CodeBody::Null(e) => {
                            (self.ide_snippet(e.span).trim().to_string(), e.is_atomic())
                        }
                        ast::CodeBody::Stmt(s) => {
                            (self.ide_snippet(s.span).trim().to_string(), false)
                        }
                        ast::CodeBody::Block(b) => {
                            (self.ide_snippet(b.span).trim().to_string(), false)
                        }
                    },
                    Some(e) => (self.ide_snippet(e.span).trim().to_string(), e.is_atomic()),
                    None => (self.ide_snippet(arg.span).trim().to_string(), false),
                }
            };
            let (text, atomic) = match slots.get(i) {
                Some(Slot::Arg(a)) => arg_text(*a),
                Some(Slot::Spread(a)) => {
                    let (text, atomic) = arg_text(*a);
                    (format!("..{text}"), atomic)
                }
                Some(Slot::Variadic(list)) => (
                    list.iter()
                        .map(|&a| arg_text(a).0)
                        .collect::<Vec<_>>()
                        .join(", "),
                    false,
                ),
                Some(Slot::Default) | None => match &param.default {
                    Some(d) => (self.ide_snippet(d.span).trim().to_string(), d.is_atomic()),
                    None => continue,
                },
            };

            subst.insert(
                name.name,
                Argument {
                    text,
                    code: is_code,
                    variadic: param.variadic,
                    atomic,
                },
            );
        }

        let source = self.ide_snippet(body.span).trim().to_string();
        let text = match substitute(&source, &subst) {
            Some(text) => text,
            None => source,
        };
        let text = match text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
            Some(inner) => dedent(inner.trim_matches('\n')),
            None => text,
        };
        let name = self.proc(proc).name.to_string();

        self.ide_note_expansion(
            span,
            IdeExpansionKind::Macro,
            text,
            super::expansions::Noted {
                detail: name,
                ..Default::default()
            },
        );
    }

    /// The literal at `string` was read for `@Interpolates` holes in `mode`.
    pub(crate) fn ide_note_interpolation(&mut self, string: Span, mode: crate::interpolate::Mode) {
        if !self.ide_wants_file(string.file) {
            return;
        }

        let Some(ide) = self.ed.facts_mut() else {
            return;
        };
        let fact = super::IdeInterpolation {
            string,
            mode,
        };

        let owner = ide.owner;

        if ide.interpolation_notes.len() < MAX_CALLS
            && !ide.interpolation_notes.of(owner).any(|f| *f == fact)
        {
            ide.interpolation_notes.push(owner, fact);
        }
    }

    /// A call at `span` resolved to `chosen` among `candidates`.
    pub(crate) fn ide_note_call(
        &mut self,
        span: Span,
        candidates: &[ProcId],
        chosen: ProcId,
        slots: &[Slot],
        args: &[CallArg],
        ambiguous: bool,
    ) {
        self.ide_note_polymorph(chosen);
        self.ide_note_callee(span, chosen);

        if !self.ide_wants_file(span.file) {
            return;
        }

        let header = self.proc(chosen).lit.header.clone();
        let mut out = Vec::new();

        for (param, slot) in slots.iter().enumerate() {
            let variadic = header.params.get(param).is_some_and(|p| p.variadic);
            let list: Vec<usize> = match slot {
                Slot::Arg(a) | Slot::Spread(a) => vec![*a],
                Slot::Variadic(l) => l.clone(),
                Slot::Default => Vec::new(),
            };

            for a in list {
                let arg = &args[a];

                out.push(IdeArg {
                    span: arg.span,
                    param,
                    named: arg.name.is_some(),
                    variadic,
                    spread: arg.spread,
                    ty: arg.op.as_ref().map(crate::sema::lower::Operand::ty),
                });
            }
        }

        let mut passed: Vec<String> = out
            .iter()
            .filter_map(|a| header.params.get(a.param)?.name.as_ref())
            .map(|name| name.name.to_string())
            .collect();

        passed.dedup();
        out.sort_by_key(|a| a.span.start);
        self.ide_note_named_args(chosen, slots, args);
        let Some(ide) = self.ed.facts_mut() else {
            return;
        };

        ide.note_passed(span, passed);
        ide.record_call(IdeCall {
            span,
            candidates: candidates.to_vec(),
            chosen,
            ambiguous,
            args: out,
        });
    }

    /// Remember which procedure the call at `span` named, whatever file it is in.
    fn ide_note_callee(&mut self, span: Span, chosen: ProcId) {
        if self.ed.sketching() {
            return;
        }

        let Some(ide) = self.ed.facts_mut() else {
            return;
        };

        ide.note_callee(span, chosen);
    }

    /// Associate only the custom-loop keyword with the actual overload selection,
    /// before expansion can fail. Call-summary deduplication and its display budget
    /// must not discard selections from other real instantiations of this loop.
    pub(crate) fn ide_note_for_keyword(&mut self, span: Span, chosen: ProcId, ambiguous: bool) {
        if self.ed.sketching() || !self.ide_wants_file(span.file) {
            return;
        }

        let keyword = Span {
            end: span.start + 3,
            ..span
        };
        let Some(ide) = self.ed.facts_mut() else {
            return;
        };

        ide.note_for_expansion(keyword, chosen, ambiguous);
    }

    /// The names a `for` declares, as the hints that make the loop read as the full
    /// `for value: T, index: s64: xs`: after a written name, its type; before the iterated
    /// expression `at`, the names and types of what is not written. `names` are the spans
    /// of the written names; a type is `None` when the loop declares no such name.
    pub(crate) fn ide_note_loop_hints(
        &mut self,
        names: [Option<Span>; 2],
        at: Span,
        types: [Option<TypeId>; 2],
    ) {
        if self.ed.sketching() || !self.ide_wants_file(at.file) {
            return;
        }

        let [value, index] = types;
        let implicit = |name, ty: Option<TypeId>| ty.map(|ty| (Some(name), ty));
        let hints: Vec<(u32, LoopHint)> = match names {
            [None, None] => {
                let parts: Vec<_> = [implicit("it", value), implicit("it_index", index)]
                    .into_iter()
                    .flatten()
                    .collect();

                (!parts.is_empty())
                    .then_some((
                        at.start,
                        LoopHint {
                            parts,
                            before: true,
                        },
                    ))
                    .into_iter()
                    .collect()
            }
            [Some(it), None] => value
                .map(|value| {
                    let parts = [Some((None, value)), implicit("it_index", index)]
                        .into_iter()
                        .flatten()
                        .collect();

                    (
                        it.end,
                        LoopHint {
                            parts,
                            before: false,
                        },
                    )
                })
                .into_iter()
                .collect(),
            [it, Some(ix)] => it
                .zip(value)
                .map(|(it, value)| (it.end, LoopHint::typed(value)))
                .into_iter()
                .chain(index.map(|index| (ix.end, LoopHint::typed(index))))
                .collect(),
        };
        let Some(ide) = self.ed.facts_mut() else {
            return;
        };

        for (offset, hint) in hints {
            let key = Span {
                start: offset,
                end: offset,
                ..at
            };

            ide.note_loop_hint(key, hint);
        }
    }

    /// Each `name = value` argument of a call to `chosen`: hovering `name` shows the
    /// parameter and its type, and go to definition goes to the parameter.
    fn ide_note_named_args(&mut self, chosen: ProcId, slots: &[Slot], args: &[CallArg]) {
        let header = self.proc(chosen).lit.header.clone();
        let sig = self.proc(chosen).sig.clone();

        self.ide_note_parameter_names(slots, args, |param| {
            let ty = sig
                .as_ref()
                .and_then(|s| s.params.get(param))
                .map_or(TypeId::COMPILE_TIME, |p| p.ty);
            (ty, header.params.get(param).and_then(|p| p.name))
        });
    }

    /// Each `name = value` argument of a call through a procedure value: `names` are the
    /// parameters of the procedure the value comes from, or of the type it is declared with,
    /// so renaming one of those renames the argument.
    pub(crate) fn ide_note_value_named_args(
        &mut self,
        names: &[Option<crate::ast::Ident>],
        types: &[TypeId],
        slots: &[Slot],
        args: &[CallArg],
    ) {
        self.ide_note_parameter_names(slots, args, |param| {
            (
                types.get(param).copied().unwrap_or(TypeId::COMPILE_TIME),
                names.get(param).copied().flatten(),
            )
        });
    }

    /// Notes each named argument in `slots` as a use of its parameter; `parameter` gives the
    /// parameter's type and its declared name.
    fn ide_note_parameter_names(
        &mut self,
        slots: &[Slot],
        args: &[CallArg],
        parameter: impl Fn(usize) -> (TypeId, Option<crate::ast::Ident>),
    ) {
        // `rest = 7, 8` names a variadic parameter with the first argument of its pack.
        let named = slots.iter().enumerate().flat_map(|(param, slot)| {
            let list: &[usize] = match slot {
                Slot::Arg(a) | Slot::Spread(a) => std::slice::from_ref(a),
                Slot::Variadic(list) => list,
                Slot::Default => &[],
            };

            list.iter()
                .filter_map(|&a| args[a].name)
                .map(move |name| (param, name))
        });

        for (param, name) in named.collect::<Vec<_>>() {
            let at = name.span;
            let (ty, declared) = parameter(param);
            let decl = declared
                .filter(|n| n.span.end > n.span.start)
                .map(|n| n.span);
            let Some(ide) = self.ed.facts_mut() else {
                return;
            };

            ide.push_ref(IdeRef {
                span: at,
                what: IdeWhat::Member(name.name),
                ty,
                decl: false,
                alias: None,
            });

            if let Some(decl) = decl {
                ide.member_uses.insert(ide.owner, (at, decl));
            }
        }
    }

    pub(super) fn ide_wants_file(&mut self, file: FileId) -> bool {
        self.ed.is_live() && self.ide_wants_pub(file)
    }
}
