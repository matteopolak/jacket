//! Recording macro and `#insert` expansions and the output a metaprogram produced.
use super::text::{bounded, dedent};
use super::{IdeExpansion, IdeExpansionKind, MAX_EXPANSIONS, MAX_VARIANTS};
use crate::ast;
use crate::ide::IdeFacts;
use crate::interp::inspect;
use crate::ir::{Global, RelocTarget};
use crate::lexer::{QuoteMode, quote};
use crate::sema::lower::Operand;
use crate::sema::value::{Aggregate, CodeId};
use crate::sema::{Compiler, Value};
use crate::source::Span;

impl IdeFacts {
    /// Every expansion recorded, in the order each site was first seen. A site several owners
    /// expanded lists the distinct results of all of them (up to `MAX_VARIANTS`) and the first
    /// output that was not empty.
    pub fn expansions(&self) -> Vec<IdeExpansion> {
        let mut sites: Vec<(u64, IdeExpansion)> = self
            .expansion_notes
            .keys()
            .filter_map(|key| {
                let mut notes = self.expansion_notes.contributions(key);
                let (at, first) = notes.next()?;
                let mut merged = first.clone();

                for (_, more) in notes {
                    for text in &more.texts {
                        if !merged.texts.contains(text) && merged.texts.len() < MAX_VARIANTS {
                            merged.texts.push(text.clone());
                        }
                    }

                    if merged.output.is_empty() {
                        merged.output.clone_from(&more.output);
                    }
                }

                Some((*at, merged))
            })
            .collect();

        sites.sort_by_key(|(at, _)| *at);
        sites.into_iter().map(|(_, e)| e).collect()
    }

    /// How many sites have an expansion.
    pub fn expansion_count(&self) -> usize {
        self.expansion_notes.len()
    }

    /// The running owner expanded the site `new` describes.
    pub(crate) fn note_expansion(&mut self, new: IdeExpansion) {
        let key = (new.span, new.kind);

        if self.expansion_notes.len() >= MAX_EXPANSIONS
            && self.expansion_notes.contributions(&key).next().is_none()
        {
            return;
        }

        self.expansion_clock += 1;
        let at = self.expansion_clock;

        self.expansion_notes
            .record(self.owner, key, (at, new), |(_, old), (_, new)| {
                for text in new.texts {
                    if !old.texts.contains(&text) && old.texts.len() < MAX_VARIANTS {
                        old.texts.push(text);
                    }
                }

                if old.output.is_empty() {
                    old.output = new.output;
                }
            });
    }
}

impl Compiler {
    // Recording

    pub(super) fn ide_note_expansion(
        &mut self,
        span: Span,
        kind: IdeExpansionKind,
        text: String,
        detail: String,
        output: String,
        literal: Option<String>,
    ) {
        let text = bounded(text);
        let Some(ide) = self.ed.facts_mut() else {
            return;
        };

        ide.note_expansion(IdeExpansion {
            span,
            kind,
            texts: vec![text],
            detail,
            output: bounded(output),
            literal,
        });
    }

    /// Bytes compile-time code has printed so far (to tell what one `#run` printed).
    pub(crate) fn ide_output_mark(&self) -> usize {
        self.ed
            .facts()
            .and_then(|i| i.output.as_ref())
            .map_or(0, |o| {
                o.try_borrow()
                    .map_or(0, |h| h.stdout.len() + h.stderr.len())
            })
    }

    fn ide_output_since(&self, mark: usize) -> String {
        let Some(out) = self.ed.facts().and_then(|i| i.output.as_ref()) else {
            return String::new();
        };
        let Ok(host) = out.try_borrow() else {
            return String::new();
        };
        // Both streams in write order; `mark` counted bytes of both.
        let mut all = Vec::new();
        let (mut o, mut e) = (0, 0);

        for &(to_stderr, n) in &host.order {
            if to_stderr {
                all.extend_from_slice(&host.stderr[e..(e + n).min(host.stderr.len())]);
                e += n;
            } else {
                all.extend_from_slice(&host.stdout[o..(o + n).min(host.stdout.len())]);
                o += n;
            }
        }

        String::from_utf8_lossy(all.get(mark..).unwrap_or(&[])).into_owned()
    }

    /// `span` widened back to the directive (`#insert`, `#if`...) written before it, when one
    /// of `names` is: the operand's span is what the compiler has.
    fn ide_widen(&self, span: Span, names: &[&str]) -> Option<Span> {
        let text = &self.src.sources.try_get(span.file)?.text;
        let start = span.start as usize;

        if start > text.len() {
            return None;
        }

        let from = text.floor_char_boundary(start.saturating_sub(512));
        let before = &text[from..start];
        let mut at = before.len();

        while let Some(hash) = before[..at].rfind('#') {
            let between = &before[hash..];

            if between.contains([';', '{', '}']) {
                return None;
            }

            let word: String = between[1..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();

            if names.contains(&word.as_str()) {
                return Some(Span {
                    start: (from + hash) as u32,
                    ..span
                });
            }

            at = hash;
        }

        None
    }

    /// Source text of a `Code` value: an expression, or a block's statements without braces.
    pub(crate) fn ide_code_text(&self, code: CodeId) -> String {
        match &*self.pr.codes[code.0 as usize] {
            ast::CodeBody::Expr(e) => self.ide_snippet(e.span).trim().to_string(),
            ast::CodeBody::Stmt(s) => self.ide_snippet(s.span).trim().to_string(),
            ast::CodeBody::Block(b) => {
                let text = self.ide_snippet(b.span).trim();

                match text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
                    Some(inner) => dedent(inner.trim_matches('\n')),
                    None => text.to_string(),
                }
            }
        }
    }

    pub(crate) fn ide_snippet(&self, span: Span) -> &str {
        let Some(file) = self.src.sources.try_get(span.file) else {
            return "";
        };
        let text = &file.text;
        let end = (span.end as usize).min(text.len());
        let start = (span.start as usize).min(end);

        text.get(start..end).unwrap_or("")
    }

    /// `#insert` evaluated `value` (a string or `Code`) to `op`.
    pub(crate) fn ide_note_insert(&mut self, value: &ast::Expr, op: &Operand) {
        if !self.ide_wants_file(value.span.file) {
            return;
        }

        let text = match op {
            Operand::Const {
                value: Value::String(s),
                ..
            } => String::from_utf8_lossy(s).into_owned(),
            Operand::Const {
                value: Value::Code(c),
                ..
            } => self.ide_code_text(*c),
            Operand::Void => String::new(),
            _ => return,
        };
        let span = self
            .ide_widen(value.span, &["insert"])
            .unwrap_or(value.span);

        if let Some(ide) = self.ed.facts_mut()
            && ide.keep_insert_text
        {
            ide.insert_sources
                .record(ide.owner, value.span, (span, text.clone()), |_, _| {});
        }

        self.ide_note_expansion(
            span,
            IdeExpansionKind::Insert,
            text,
            String::new(),
            String::new(),
            None,
        );
    }

    /// `#run` at `span` produced `op`; compile-time output past `mark` is what it printed.
    pub(crate) fn ide_note_run(&mut self, span: Span, op: &Operand, mark: usize) {
        if !self.ide_wants_file(span.file) {
            return;
        }

        let output = self.ide_output_since(mark);
        let (text, detail, literal) = match op {
            Operand::Const {
                value,
                ty,
                ..
            } => {
                let literal = self.ide_literal(value);
                let text = literal.clone().unwrap_or_else(|| match value {
                    Value::Proc(p) => self.proc(*p).name.to_string(),
                    Value::Code(c) => format!("#code {}", self.ide_code_text(*c)),
                    Value::Bytes(aggregate) => self
                        .ide_aggregate_text(*ty, aggregate)
                        .unwrap_or_else(|| format!("{}.{{…}}", self.ty.types.name(*ty))),
                    other => other.render(&self.ty.types, true),
                });

                (text, self.ty.types.name(*ty), literal)
            }
            Operand::Type(t) => {
                let name = self.ty.types.name(*t);
                (name.clone(), "Type".into(), Some(name))
            }
            Operand::Procs(ps) => (
                ps.first()
                    .map(|&p| self.proc(p).name.to_string())
                    .unwrap_or_default(),
                "procedure".into(),
                None,
            ),
            Operand::Void => (String::new(), "void".into(), None),
            _ => return,
        };

        self.ide_note_expansion(span, IdeExpansionKind::Run, text, detail, output, literal);
    }

    /// An aggregate constant as the debugger shows a variable of its type: the same formatter
    /// (`interp::inspect`), reading the constant's bytes and the data its pointers lead to.
    fn ide_aggregate_text(
        &mut self,
        ty: crate::types::TypeId,
        aggregate: &Aggregate,
    ) -> Option<String> {
        let mut types = crate::fxhash::HashMap::default();

        self.describe_closure(vec![ty.0], &mut types);

        let memory = ConstMemory::new(
            aggregate,
            &self.out.program.globals,
            self.ty.types.data_layout(),
        );
        let tables = inspect::ProgramTypes {
            debug_types: &types,
            memory: &memory,
        };
        let place = inspect::Place {
            addr: ConstMemory::BASE,
            ty: u64::from(ty.0),
        };

        Some(inspect::summary(&tables, &memory, place))
    }

    /// A constant as Jai source, when it has a literal form.
    pub(super) fn ide_literal(&self, value: &Value) -> Option<String> {
        Some(match value {
            Value::Int(v) => v.to_string(),
            Value::Float(v, _) => {
                let text = format!("{v}");

                if text.contains(['.', 'e', 'i', 'N']) {
                    text
                } else {
                    format!("{text}.0")
                }
            }
            Value::Bool(b) => b.to_string(),
            Value::Null => "null".into(),
            Value::String(s) => quote(&String::from_utf8_lossy(s), QuoteMode::FormatString),
            Value::Type(t) => self.ty.types.name(*t),
            _ => return None,
        })
    }

    /// A static condition (`#if`, `#ifx`, `#assert`) at `cond` evaluated to `holds`.
    pub(crate) fn ide_note_condition(&mut self, cond: &ast::Expr, holds: bool) {
        if !self.ide_wants_file(cond.span.file) {
            return;
        }

        let Some(span) = self.ide_widen(cond.span, &["if", "ifx", "assert"]) else {
            return;
        };

        self.ide_note_expansion(
            span,
            IdeExpansionKind::If,
            holds.to_string(),
            String::new(),
            String::new(),
            None,
        );
    }
}

/// The bytes of an aggregate constant at a made-up address, and after them the data of every
/// global its pointers name (strings, arrays), so the formatter can follow them.
struct ConstMemory {
    regions: Vec<(u64, Vec<u8>)>,
}

impl ConstMemory {
    /// Where the constant itself is.
    const BASE: u64 = 1 << 20;
    /// The most globals followed; a constant that points at more shows the rest as unreadable.
    const MAX_GLOBALS: usize = 64;

    fn new(aggregate: &Aggregate, globals: &[Global], layout: &crate::layout::DataLayout) -> Self {
        let mut regions: Vec<(u64, Vec<u8>)> = vec![(Self::BASE, aggregate.bytes.clone())];
        let mut placed: Vec<(usize, u64)> = Vec::new();
        let mut at = 0;

        while at < regions.len() {
            let relocs = if at == 0 {
                aggregate.relocs.clone()
            } else {
                globals[placed[at - 1].0].relocs.clone()
            };

            for reloc in relocs {
                let value = match reloc.target {
                    RelocTarget::Global(g) => {
                        let id = g.0 as usize;
                        let known = placed.iter().find(|(p, _)| *p == id).map(|(_, base)| *base);
                        let base = match known {
                            Some(base) => base,
                            None if placed.len() < Self::MAX_GLOBALS && id < globals.len() => {
                                let global = &globals[id];
                                let mut bytes = global.init.clone();

                                bytes.resize(global.size as usize, 0);

                                let last = regions
                                    .last()
                                    .map_or(Self::BASE, |(b, d)| b + d.len() as u64);
                                let base = (last + 4096) & !4095;

                                regions.push((base, bytes));
                                placed.push((id, base));
                                base
                            }
                            None => continue,
                        };

                        base.wrapping_add_signed(reloc.addend)
                    }
                    // A procedure has no data to follow; any address says it is not null.
                    _ => 1,
                };
                let offset = reloc.offset as usize;
                let width = layout.pointer_size as usize;

                if let Some(slot) = regions[at].1.get_mut(offset..offset + width) {
                    layout.write_ptr(slot, value);
                }
            }

            at += 1;
        }

        Self {
            regions,
        }
    }
}

impl inspect::Memory for ConstMemory {
    fn read(&self, addr: u64, len: usize) -> Option<Vec<u8>> {
        let end = addr.checked_add(len as u64)?;

        self.regions.iter().find_map(|(base, bytes)| {
            let limit = base + bytes.len() as u64;

            (addr >= *base && end <= limit)
                .then(|| bytes[(addr - base) as usize..(end - base) as usize].to_vec())
        })
    }
}
