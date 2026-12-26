//! Call, signature and callee queries.
use std::ops::Range;

use super::touches;
use super::{IdeArgInfo, IdeCall, IdeCallInfo, IdeExpansion, IdeSignature};
use crate::intern::Sym;
use crate::sema::scope::{Found, Resolved, ScopeId};
use crate::sema::value::ProcId;
use crate::sema::{Compiler, Value};
use crate::source::FileId;
use crate::source::Span;
use crate::types::TypeId;
use crate::types::TypeKind;

impl Compiler {
    // Queries

    /// Expansions recorded in `file`.
    pub fn ide_expansions(&self, file: FileId) -> Vec<IdeExpansion> {
        self.ed.facts().map_or_default(|ide| {
            ide.expansions()
                .into_iter()
                .filter(|e| e.span.file == file)
                .collect()
        })
    }

    /// The hints on the names of loops of `file` that touch `within` (byte offsets): (offset,
    /// label, whether it goes before the iterated expression). Together they read as
    /// `for value: T, index: s64: xs`.
    pub fn ide_loop_hints(&self, file: FileId, within: Range<u32>) -> Vec<(u32, String, bool)> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };

        // The sites are checked before their hints are looked up: most are in other files.
        ide.loop_hints
            .keys()
            .filter(|at| at.file == file && touches(**at, &within))
            .filter_map(|&at| {
                let hint = ide.loop_hint(at)??;
                let mut label = hint
                    .parts
                    .iter()
                    .map(|(name, ty)| {
                        let ty = self.ty.types.name(*ty);

                        match name {
                            Some(name) => format!("{name}: {ty}"),
                            None => format!(": {ty}"),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");

                if hint.before {
                    label.push(':');
                }

                Some((at.start, label, hint.before))
            })
            .collect()
    }

    /// The literals of `file` read for `@Interpolates` holes.
    pub fn ide_interpolations(&self, file: FileId) -> Vec<super::IdeInterpolation> {
        self.ed.facts().map_or_default(|ide| {
            ide.interpolations()
                .into_iter()
                .filter(|i| i.string.file == file)
                .collect()
        })
    }

    /// Calls recorded in `file` that touch `within` (byte offsets), described: describing
    /// costs, and a file can hold thousands of calls.
    pub fn ide_calls(&mut self, file: FileId, within: Range<u32>) -> Vec<IdeCallInfo> {
        let calls: Vec<IdeCall> = self
            .ed
            .facts()
            .map_or_default(|ide| ide.calls_within(file, within).cloned().collect());
        calls.into_iter().map(|c| self.ide_call_info(&c)).collect()
    }

    /// The type of the parameter each argument is passed to, for the calls of `file` that
    /// touch `within`: (the argument's span, the type spelled in full). A variadic argument has
    /// the element's type. Calls that several overloads fitted equally well are left out.
    pub fn ide_argument_types(&self, file: FileId, within: Range<u32>) -> Vec<(Span, String)> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };

        ide.calls_within(file, within)
            .filter(|c| !c.ambiguous)
            .flat_map(|c| {
                c.args.iter().filter_map(|a| {
                    let ty = self.proc(c.chosen).sig.as_ref()?.params.get(a.param)?.ty;
                    let ty = match self.ty.types.kind(ty) {
                        TypeKind::Array {
                            elem, ..
                        } if a.variadic && !a.spread => *elem,
                        _ => ty,
                    };

                    Some((a.span, self.ty.types.full_name(ty)))
                })
            })
            .collect()
    }

    /// The recorded calls whose span `within` takes, each as that span and the span of the
    /// procedure it chose: what `ide_calls` resolves, without describing the candidates.
    pub fn ide_call_targets(&self, within: impl Fn(Span) -> bool) -> Vec<(Span, Span)> {
        self.ed.facts().map_or_default(|ide| {
            ide.calls()
                .filter(|c| within(c.span))
                .map(|c| (c.span, self.proc(c.chosen).span))
                .collect()
        })
    }

    /// The overload the call whose callee name is at `name` resolved to, out of the set `ps`
    /// that name stands for. `None` when no call was recorded there, or when several
    /// candidates fitted equally well.
    pub fn ide_resolved_overload(&self, name: Span, ps: &[ProcId]) -> Option<ProcId> {
        if ps.len() < 2 {
            return None;
        }

        let ide = self.ed.facts()?;
        // By position: a lint asks this of every call it looks at.
        let call = ide
            .calls_within(name.file, name.start..name.end)
            .filter(|c| {
                c.span.start <= name.start
                    && name.end <= c.span.end
                    && c.candidates == ps
                    && !self
                        .src
                        .sources
                        .snippet(Span {
                            end: name.end,
                            ..c.span
                        })
                        .contains('(')
            })
            .min_by_key(|c| c.span.end - c.span.start)?;

        if call.ambiguous {
            return None;
        }

        let chosen = self.proc(call.chosen).span;
        ps.iter().copied().find(|&p| self.proc(p).span == chosen)
    }

    /// A procedure's header, for signature help.
    pub fn ide_signature(&self, p: ProcId) -> IdeSignature {
        let info = self.proc(p);
        let header = &info.lit.header;
        let params: Vec<String> = header
            .params
            .iter()
            .map(|param| self.ide_snippet(param.span).trim().to_string())
            .collect();
        let param_names = header
            .params
            .iter()
            .map(|param| param.name.map_or_default(|n| n.name.to_string()))
            .collect();
        let head = self.ide_header_text(p);
        let head = head.lines().next().unwrap_or("").trim();
        let head = head.trim_end_matches('{').trim_end();

        IdeSignature {
            label: format!("{} :: {}", info.name, head),
            params,
            param_names,
            span: info.span,
        }
    }

    fn ide_call_info(&mut self, call: &IdeCall) -> IdeCallInfo {
        let chosen_span = self.proc(call.chosen).span;
        let mut signatures: Vec<IdeSignature> = call
            .candidates
            .iter()
            .map(|&p| self.ide_signature(p))
            .collect();
        let active = if let Some(i) = signatures.iter().position(|s| s.span == chosen_span) {
            i
        } else {
            signatures.push(self.ide_signature(call.chosen));
            signatures.len() - 1
        };
        let header = self.proc(call.chosen).lit.header.clone();
        let format_param = self
            .format_string_param(call.chosen, chosen_span)
            .filter(|_| self.is_print_like(call.chosen));
        let args = call
            .args
            .iter()
            .map(|a| IdeArgInfo {
                span: a.span,
                param: a.param,
                param_name: header
                    .params
                    .get(a.param)
                    .and_then(|p| p.name)
                    .map_or_default(|n| n.name.to_string()),
                named: a.named,
                variadic: a.variadic,
                spread: a.spread,
                ty: a
                    .ty
                    .filter(|&t| t != TypeId::COMPILE_TIME)
                    .map(|t| self.ty.types.name(t)),
            })
            .collect();

        IdeCallInfo {
            span: call.span,
            signatures,
            active,
            args,
            format_param,
        }
    }

    /// The signature of the procedure-typed variable, constant or member `chain` (`f`,
    /// `s.callback`) names from `scope`. A procedure type carries no parameter names, so the
    /// parameters are shown by type.
    pub fn ide_callee_value(&mut self, scope: ScopeId, chain: &[Sym]) -> Option<IdeSignature> {
        let Some(crate::ide::IdeReceiver::Value(mut ty)) = self.ide_receiver(scope, chain) else {
            return None;
        };

        while let Some(inner) = self.ty.types.pointee(ty) {
            ty = inner;
        }

        let TypeKind::Proc(proc) = self.ty.types.kind(ty).clone() else {
            return None;
        };
        let mut params: Vec<String> = proc.params.iter().map(|&t| self.ty.types.name(t)).collect();

        if let Some(at) = proc.variadic
            && let Some(variadic) = proc.params.get(at)
            && let TypeKind::Array {
                elem, ..
            } = self.ty.types.kind(*variadic)
        {
            let elem = *elem;

            if let Some(slot) = params.get_mut(at) {
                *slot = format!("..{}", self.ty.types.name(elem));
            }
        }

        let returns: Vec<String> = proc
            .returns
            .iter()
            .map(|&t| self.ty.types.name(t))
            .collect();
        let mut label = format!("{}: ({})", chain.last()?, params.join(", "));

        if !returns.is_empty() {
            label.push_str(&format!(" -> {}", returns.join(", ")));
        }

        Some(IdeSignature {
            label,
            param_names: vec![String::new(); params.len()],
            params,
            span: Span::NONE,
        })
    }

    /// Procedures `chain` (`name` or `Module.name`) names from `scope`, for signature help
    /// while the call is being typed (and does not parse yet).
    pub fn ide_callee(&mut self, scope: ScopeId, chain: &[Sym]) -> Vec<ProcId> {
        let Some((last, first)) = chain.split_last() else {
            return Vec::new();
        };
        let ids = if first.is_empty() {
            match self.lookup_full(scope, *last) {
                Ok(Found::Entities(ids)) => ids,
                _ => return Vec::new(),
            }
        } else {
            match self.ide_receiver(scope, first) {
                Some(crate::ide::IdeReceiver::Module(m)) => {
                    match self.module_member_lookup(m, *last) {
                        Ok(Found::Entities(ids)) => ids,
                        _ => return Vec::new(),
                    }
                }
                _ => return Vec::new(),
            }
        };
        let mut out = Vec::new();

        for id in ids {
            match self.resolve_entity(id) {
                Ok(
                    Resolved::Proc(p)
                    | Resolved::Const {
                        value: Value::Proc(p),
                        ..
                    },
                ) => out.push(p),
                Ok(Resolved::ProcSet(ps)) => out.extend(ps),
                _ => {}
            }
        }

        out.dedup();
        out
    }
}
