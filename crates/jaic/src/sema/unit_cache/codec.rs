//! The bytes of a unit's records: what the project store keeps on disk and `jailsp` keeps in memory
//! ([module cache](../../../../../docs/maintainers/compiler/module-cache.md#step-a-writing-and-loading-a-unit)).
//!
//! A plain binary form: integers little-endian, a length before each string, byte string and
//! list, a tag byte before each variant. [`decode`] rejects anything it cannot read, so a damaged
//! file is a miss, never a wrong answer.
#![allow(
    clippy::disallowed_methods,
    reason = "the bytes of a record are fixed little-endian whatever the host or the target"
)]

use super::records::{
    Answer, ArrayShape, DiagnosticRecord, EntityRecord, EntityRef, FieldRecord, FileRecord,
    FloatFlags, Outcome, ParamRecord, ProcShape, ScopeSlot, ScopeStatement, SignatureRecord,
    SpanRecord, StatementKind, StatementRecord, SymReloc, SymTarget, SymValue, TemplateKind,
    TemplateShape, TypeRecord, TypeRef, UnitRecords, UnitRef, WideFloatKind,
};

const MAGIC: &[u8; 8] = b"jaiunit1";

/// The bytes of `records`.
pub fn encode(records: &UnitRecords) -> Vec<u8> {
    let mut w = Out(MAGIC.to_vec());

    w.unit_records(records);
    w.0
}

/// The records `bytes` hold, or `None` when they are not the bytes of a unit.
pub fn decode(bytes: &[u8]) -> Option<UnitRecords> {
    let mut r = In(bytes.strip_prefix(MAGIC.as_slice())?);
    let records = r.unit_records()?;

    r.0.is_empty().then_some(records)
}

struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }

    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    fn i128(&mut self, v: i128) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }

    fn bytes(&mut self, v: &[u8]) {
        self.u32(v.len() as u32);
        self.0.extend_from_slice(v);
    }

    fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }

    fn opt<T>(&mut self, v: Option<&T>, f: impl FnOnce(&mut Self, &T)) {
        match v {
            Some(v) => {
                self.u8(1);
                f(self, v);
            }
            None => self.u8(0),
        }
    }

    fn list<T>(&mut self, v: &[T], mut f: impl FnMut(&mut Self, &T)) {
        self.u32(v.len() as u32);

        for item in v {
            f(self, item);
        }
    }

    fn span(&mut self, s: &SpanRecord) {
        self.u32(s.file);
        self.u32(s.start);
        self.u32(s.end);
    }

    fn unit_ref(&mut self, u: &UnitRef) {
        self.str(&u.path);
        self.list(&u.params, |w, (name, value)| {
            w.str(name);
            w.sym_value(value);
        });
    }

    fn entity_ref(&mut self, e: &EntityRef) {
        self.unit_ref(&e.unit);
        self.list(&e.path, |w, p| w.str(p));
        self.u32(e.ordinal);
    }

    fn type_ref(&mut self, t: &TypeRef) {
        match t {
            TypeRef::Void => self.u8(0),
            TypeRef::Bool => self.u8(1),
            TypeRef::Int {
                bits,
                signed,
            } => {
                self.u8(2);
                self.u8(*bits);
                self.bool(*signed);
            }
            TypeRef::Float {
                bits,
            } => {
                self.u8(3);
                self.u8(*bits);
            }
            TypeRef::WideFloat(k) => {
                self.u8(4);
                self.u8(match k {
                    WideFloatKind::X87 => 0,
                    WideFloatKind::Binary128 => 1,
                    WideFloatKind::Binary16 => 2,
                    WideFloatKind::LongBinary128 => 3,
                });
            }
            TypeRef::WideInt {
                signed,
            } => {
                self.u8(5);
                self.bool(*signed);
            }
            TypeRef::String => self.u8(6),
            TypeRef::Type => self.u8(7),
            TypeRef::Any => self.u8(8),
            TypeRef::Code => self.u8(9),
            TypeRef::Scope => self.u8(10),
            TypeRef::Null => self.u8(11),
            TypeRef::CompileTimeOnly => self.u8(12),
            TypeRef::PolyParam => self.u8(13),
            TypeRef::Pointer(to) => {
                self.u8(14);
                self.type_ref(to);
            }
            TypeRef::Array {
                elem,
                kind,
            } => {
                self.u8(15);
                self.type_ref(elem);

                match kind {
                    ArrayShape::Fixed(n) => {
                        self.u8(0);
                        self.u64(*n);
                    }
                    ArrayShape::View => self.u8(1),
                    ArrayShape::Resizable => self.u8(2),
                }
            }
            TypeRef::Proc(p) => {
                self.u8(16);
                self.list(&p.params, Out::type_ref);
                self.list(&p.returns, Out::type_ref);
                self.opt(p.variadic.as_ref(), |w, v| w.u32(*v));

                for flag in [
                    p.c_varargs,
                    p.c_call,
                    p.no_context,
                    p.non_pod_return,
                    p.cpp_method,
                ] {
                    self.bool(flag);
                }
            }
            TypeRef::Nominal {
                entity,
                args,
            } => {
                self.u8(17);
                self.entity_ref(entity);
                self.list(args, Out::sym_value);
            }
            TypeRef::Context => self.u8(19),
            TypeRef::PolyStruct {
                entity,
            } => {
                self.u8(18);
                self.entity_ref(entity);
            }
        }
    }

    fn sym_value(&mut self, v: &SymValue) {
        match v {
            SymValue::Int(i) => {
                self.u8(0);
                self.i128(*i);
            }
            SymValue::Float(bits, f) => {
                self.u8(1);
                self.u64(*bits);
                self.bool(f.defaults_to_float64);
                self.bool(f.requires_float64);
                self.bool(f.requires_float64_for_digits);
            }
            SymValue::Bool(b) => {
                self.u8(2);
                self.bool(*b);
            }
            SymValue::String(s) => {
                self.u8(3);
                self.bytes(s);
            }
            SymValue::Type(t) => {
                self.u8(4);
                self.type_ref(t);
            }
            SymValue::Null => self.u8(5),
            SymValue::Proc(e) => {
                self.u8(6);
                self.entity_ref(e);
            }
            SymValue::Bytes(b) => {
                self.u8(7);
                self.bytes(b);
            }
            SymValue::Void => self.u8(8),
            SymValue::Anonymous(v) => {
                self.u8(11);
                self.i128(*v);
            }
            SymValue::Constant(t, v) => {
                self.u8(10);
                self.type_ref(t);
                self.i128(*v);
            }
            SymValue::Pointers(b, relocs) => {
                self.u8(9);
                self.bytes(b);
                self.relocs(relocs);
            }
        }
    }

    fn relocs(&mut self, relocs: &[SymReloc]) {
        self.u32(u32::try_from(relocs.len()).expect("fewer relocations than u32"));

        for r in relocs {
            self.u64(r.offset);
            self.u64(r.addend.cast_unsigned());

            match &r.target {
                SymTarget::TypeInfo(t) => {
                    self.u8(0);
                    self.type_ref(t);
                }
                SymTarget::Proc(e) => {
                    self.u8(1);
                    self.entity_ref(e);
                }
                SymTarget::String(b) => {
                    self.u8(2);
                    self.bytes(b);
                }
                SymTarget::Data {
                    bytes,
                    align,
                    relocs,
                } => {
                    self.u8(3);
                    self.bytes(bytes);
                    self.u64(*align);
                    self.relocs(relocs);
                }
            }
        }
    }

    fn diagnostic(&mut self, d: &DiagnosticRecord) {
        self.str(&d.code);
        self.bool(d.warning);
        self.str(&d.message);
        self.opt(d.span.as_ref(), Out::span);
        self.opt(d.label.as_ref(), |w, s| w.str(s));
        self.list(&d.notes, |w, (span, text)| {
            w.opt(span.as_ref(), Out::span);
            w.str(text);
        });
        self.list(&d.help, |w, h| w.str(h));
    }

    fn signature(&mut self, s: &SignatureRecord) {
        self.list(&s.params, |w, p: &ParamRecord| {
            w.opt(p.name.as_ref(), |w, n| w.str(n));
            w.type_ref(&p.ty);
            w.opt(p.default.as_ref(), Out::span);
            w.bool(p.variadic);
            w.bool(p.using);
            w.bool(p.discard);
            w.opt(p.span.as_ref(), Out::span);
        });
        self.list(&s.returns, Out::type_ref);
        self.list(&s.return_names, |w, n| w.opt(n.as_ref(), |w, n| w.str(n)));
        self.type_ref(&s.ty);
        self.bool(s.has_context);
        self.bool(s.c_call);
        self.bool(s.c_varargs);
    }

    fn type_record(&mut self, t: &TypeRecord) {
        match t {
            TypeRecord::Struct {
                is_union,
                fields,
                size,
                align,
                span,
            } => {
                self.u8(0);
                self.bool(*is_union);
                self.list(fields, |w, f: &FieldRecord| {
                    w.opt(f.name.as_ref(), |w, n| w.str(n));
                    w.type_ref(&f.ty);
                    w.u64(f.offset);
                    w.u64(f.align);

                    for flag in [f.using, f.as_, f.overlay, f.placed] {
                        w.bool(flag);
                    }

                    w.list(&f.notes, |w, (text, span)| {
                        w.str(text);
                        w.opt(span.as_ref(), Out::span);
                    });
                    w.opt(f.span.as_ref(), Out::span);
                });
                self.u64(*size);
                self.u64(*align);
                self.opt(span.as_ref(), Out::span);
            }
            TypeRecord::Enum {
                base,
                members,
                is_flags,
                specified,
                complete,
                span,
            } => {
                self.u8(1);
                self.type_ref(base);
                self.list(members, |w, (name, value)| {
                    w.str(name);
                    w.i128(*value);
                });
                self.bool(*is_flags);
                self.bool(*specified);
                self.bool(*complete);
                self.opt(span.as_ref(), Out::span);
            }
            TypeRecord::Distinct {
                base,
                isa,
                from,
            } => {
                self.u8(2);
                self.type_ref(base);
                self.bool(*isa);
                self.list(from, Out::type_ref);
            }
        }
    }

    fn answer(&mut self, a: &Answer) {
        match a {
            Answer::Const {
                value,
                ty,
            } => {
                self.u8(0);
                self.sym_value(value);
                self.type_ref(ty);
            }
            Answer::Proc(s) => {
                self.u8(1);
                self.signature(s);
            }
            Answer::ProcSet(set) => {
                self.u8(2);
                self.list(set, Out::entity_ref);
            }
            Answer::Global {
                ty,
                init,
                relocs,
            } => {
                self.u8(3);
                self.type_ref(ty);
                self.bytes(init);
                self.relocs(relocs);
            }
            Answer::Type(t) => {
                self.u8(4);
                self.type_record(t);
            }
            Answer::Template(t) => {
                self.u8(5);
                self.u8(match t.kind {
                    TemplateKind::Proc => 0,
                    TemplateKind::Macro => 1,
                    TemplateKind::Struct => 2,
                });
                self.span(&t.declaration);
            }
        }
    }

    fn entity(&mut self, e: &EntityRecord) {
        self.str(&e.name);

        match e.scope {
            ScopeSlot::Module => self.u8(0),
            ScopeSlot::File(i) => {
                self.u8(1);
                self.u32(i);
            }
        }

        self.bool(e.exported);
        self.bool(e.file_private);
        self.u32(e.order);
        self.u32(e.ordinal);
        self.opt(e.span.as_ref(), Out::span);
        self.opt(e.declaration.as_ref(), Out::span);
        self.u32(e.index);
        self.bool(e.untyped_const);

        match &e.outcome {
            Outcome::Resolved(a) => {
                self.u8(0);
                self.answer(a);
            }
            Outcome::Failed(d) => {
                self.u8(1);
                self.diagnostic(d);
            }
            Outcome::Unrecorded => self.u8(2),
        }
    }

    fn unit_records(&mut self, r: &UnitRecords) {
        self.unit_ref(&r.unit);
        self.list(&r.files, |w, f: &FileRecord| {
            w.str(&f.path);
            w.list(&f.statements, |w, s: &StatementRecord| {
                w.span(&s.range);
                w.u32(u32::from(s.nested));

                match s.kind {
                    StatementKind::Declaration => w.u8(0),
                    StatementKind::Directive => w.u8(1),
                    StatementKind::Load(i) => {
                        w.u8(2);
                        w.u32(i);
                    }
                    StatementKind::Checked => w.u8(4),
                    StatementKind::Scope(k) => {
                        w.u8(3);
                        w.u8(match k {
                            ScopeStatement::File => 0,
                            ScopeStatement::Export => 1,
                            ScopeStatement::Module => 2,
                        });
                    }
                }

                match &s.stub {
                    None => w.bool(false),
                    Some(t) => {
                        w.bool(true);
                        w.str(&t.name);

                        for v in [
                            t.name_start,
                            t.name_end,
                            t.start,
                            t.end,
                            t.value_start,
                            t.value_end,
                        ] {
                            w.u32(v);
                        }

                        w.bool(t.newline);

                        for v in t.context {
                            w.u32(u32::from(v));
                        }
                    }
                }
            });
        });
        self.list(&r.entities, Out::entity);
        self.list(&r.nested_types, |w, (path, t)| {
            w.list(path, |w, p| w.str(p));
            w.type_record(t);
        });
    }
}

struct In<'a>(&'a [u8]);

impl In<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let (head, rest) = self.0.split_at_checked(n)?;

        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn bool(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    fn i128(&mut self) -> Option<i128> {
        Some(i128::from_le_bytes(self.take(16)?.try_into().ok()?))
    }

    fn bytes(&mut self) -> Option<Vec<u8>> {
        let n = self.u32()? as usize;

        Some(self.take(n)?.to_vec())
    }

    fn str(&mut self) -> Option<String> {
        String::from_utf8(self.bytes()?).ok()
    }

    fn opt<T>(&mut self, f: impl FnOnce(&mut Self) -> Option<T>) -> Option<Option<T>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(f(self)?)),
            _ => None,
        }
    }

    fn list<T>(&mut self, mut f: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let n = self.u32()? as usize;
        // Each item takes a byte at least: a count larger than what is left is damage.
        let mut out = Vec::with_capacity(n.min(self.0.len()));

        for _ in 0..n {
            out.push(f(self)?);
        }

        Some(out)
    }

    fn span(&mut self) -> Option<SpanRecord> {
        Some(SpanRecord {
            file: self.u32()?,
            start: self.u32()?,
            end: self.u32()?,
        })
    }

    fn unit_ref(&mut self) -> Option<UnitRef> {
        Some(UnitRef {
            path: self.str()?,
            params: self.list(|r| Some((r.str()?, r.sym_value()?)))?,
        })
    }

    fn entity_ref(&mut self) -> Option<EntityRef> {
        Some(EntityRef {
            unit: self.unit_ref()?,
            path: self.list(In::str)?,
            ordinal: self.u32()?,
        })
    }

    fn type_ref(&mut self) -> Option<TypeRef> {
        Some(match self.u8()? {
            0 => TypeRef::Void,
            1 => TypeRef::Bool,
            2 => TypeRef::Int {
                bits: self.u8()?,
                signed: self.bool()?,
            },
            3 => TypeRef::Float {
                bits: self.u8()?,
            },
            4 => TypeRef::WideFloat(match self.u8()? {
                0 => WideFloatKind::X87,
                1 => WideFloatKind::Binary128,
                2 => WideFloatKind::Binary16,
                3 => WideFloatKind::LongBinary128,
                _ => return None,
            }),
            5 => TypeRef::WideInt {
                signed: self.bool()?,
            },
            6 => TypeRef::String,
            7 => TypeRef::Type,
            8 => TypeRef::Any,
            9 => TypeRef::Code,
            10 => TypeRef::Scope,
            11 => TypeRef::Null,
            12 => TypeRef::CompileTimeOnly,
            13 => TypeRef::PolyParam,
            14 => TypeRef::Pointer(Box::new(self.type_ref()?)),
            15 => TypeRef::Array {
                elem: Box::new(self.type_ref()?),
                kind: match self.u8()? {
                    0 => ArrayShape::Fixed(self.u64()?),
                    1 => ArrayShape::View,
                    2 => ArrayShape::Resizable,
                    _ => return None,
                },
            },
            16 => TypeRef::Proc(Box::new(ProcShape {
                params: self.list(In::type_ref)?,
                returns: self.list(In::type_ref)?,
                variadic: self.opt(In::u32)?,
                c_varargs: self.bool()?,
                c_call: self.bool()?,
                no_context: self.bool()?,
                non_pod_return: self.bool()?,
                cpp_method: self.bool()?,
            })),
            17 => TypeRef::Nominal {
                entity: self.entity_ref()?,
                args: self.list(In::sym_value)?,
            },
            19 => TypeRef::Context,
            18 => TypeRef::PolyStruct {
                entity: self.entity_ref()?,
            },
            _ => return None,
        })
    }

    fn sym_value(&mut self) -> Option<SymValue> {
        Some(match self.u8()? {
            0 => SymValue::Int(self.i128()?),
            1 => SymValue::Float(
                self.u64()?,
                FloatFlags {
                    defaults_to_float64: self.bool()?,
                    requires_float64: self.bool()?,
                    requires_float64_for_digits: self.bool()?,
                },
            ),
            2 => SymValue::Bool(self.bool()?),
            3 => SymValue::String(self.bytes()?),
            4 => SymValue::Type(self.type_ref()?),
            5 => SymValue::Null,
            6 => SymValue::Proc(self.entity_ref()?),
            7 => SymValue::Bytes(self.bytes()?),
            8 => SymValue::Void,
            9 => {
                let bytes = self.bytes()?;

                SymValue::Pointers(bytes, self.relocs()?)
            }
            11 => SymValue::Anonymous(self.i128()?),
            10 => SymValue::Constant(self.type_ref()?, self.i128()?),
            _ => return None,
        })
    }

    fn relocs(&mut self) -> Option<Vec<SymReloc>> {
        let count = self.u32()?;
        let mut relocs = Vec::new();

        for _ in 0..count {
            let offset = self.u64()?;
            let addend = self.u64()?.cast_signed();
            let target = match self.u8()? {
                0 => SymTarget::TypeInfo(self.type_ref()?),
                1 => SymTarget::Proc(self.entity_ref()?),
                2 => SymTarget::String(self.bytes()?),
                3 => SymTarget::Data {
                    bytes: self.bytes()?,
                    align: self.u64()?,
                    relocs: self.relocs()?,
                },
                _ => return None,
            };

            relocs.push(SymReloc {
                offset,
                target,
                addend,
            });
        }

        Some(relocs)
    }

    fn diagnostic(&mut self) -> Option<DiagnosticRecord> {
        Some(DiagnosticRecord {
            code: self.str()?,
            warning: self.bool()?,
            message: self.str()?,
            span: self.opt(In::span)?,
            label: self.opt(In::str)?,
            notes: self.list(|r| Some((r.opt(In::span)?, r.str()?)))?,
            help: self.list(In::str)?,
        })
    }

    fn signature(&mut self) -> Option<SignatureRecord> {
        Some(SignatureRecord {
            params: self.list(|r| {
                Some(ParamRecord {
                    name: r.opt(In::str)?,
                    ty: r.type_ref()?,
                    default: r.opt(In::span)?,
                    variadic: r.bool()?,
                    using: r.bool()?,
                    discard: r.bool()?,
                    span: r.opt(In::span)?,
                })
            })?,
            returns: self.list(In::type_ref)?,
            return_names: self.list(|r| r.opt(In::str))?,
            ty: self.type_ref()?,
            has_context: self.bool()?,
            c_call: self.bool()?,
            c_varargs: self.bool()?,
        })
    }

    fn type_record(&mut self) -> Option<TypeRecord> {
        Some(match self.u8()? {
            0 => TypeRecord::Struct {
                is_union: self.bool()?,
                fields: self.list(|r| {
                    Some(FieldRecord {
                        name: r.opt(In::str)?,
                        ty: r.type_ref()?,
                        offset: r.u64()?,
                        align: r.u64()?,
                        using: r.bool()?,
                        as_: r.bool()?,
                        overlay: r.bool()?,
                        placed: r.bool()?,
                        notes: r.list(|r| Some((r.str()?, r.opt(In::span)?)))?,
                        span: r.opt(In::span)?,
                    })
                })?,
                size: self.u64()?,
                align: self.u64()?,
                span: self.opt(In::span)?,
            },
            1 => TypeRecord::Enum {
                base: self.type_ref()?,
                members: self.list(|r| Some((r.str()?, r.i128()?)))?,
                is_flags: self.bool()?,
                specified: self.bool()?,
                complete: self.bool()?,
                span: self.opt(In::span)?,
            },
            2 => TypeRecord::Distinct {
                base: self.type_ref()?,
                isa: self.bool()?,
                from: self.list(In::type_ref)?,
            },
            _ => return None,
        })
    }

    fn answer(&mut self) -> Option<Answer> {
        Some(match self.u8()? {
            0 => Answer::Const {
                value: self.sym_value()?,
                ty: self.type_ref()?,
            },
            1 => Answer::Proc(self.signature()?),
            2 => Answer::ProcSet(self.list(In::entity_ref)?),
            3 => Answer::Global {
                ty: self.type_ref()?,
                init: self.bytes()?,
                relocs: self.relocs()?,
            },
            4 => Answer::Type(self.type_record()?),
            5 => Answer::Template(TemplateShape {
                kind: match self.u8()? {
                    0 => TemplateKind::Proc,
                    1 => TemplateKind::Macro,
                    2 => TemplateKind::Struct,
                    _ => return None,
                },
                declaration: self.span()?,
            }),
            _ => return None,
        })
    }

    fn entity(&mut self) -> Option<EntityRecord> {
        Some(EntityRecord {
            name: self.str()?,
            scope: match self.u8()? {
                0 => ScopeSlot::Module,
                1 => ScopeSlot::File(self.u32()?),
                _ => return None,
            },
            exported: self.bool()?,
            file_private: self.bool()?,
            order: self.u32()?,
            ordinal: self.u32()?,
            span: self.opt(In::span)?,
            declaration: self.opt(In::span)?,
            index: self.u32()?,
            untyped_const: self.bool()?,
            outcome: match self.u8()? {
                0 => Outcome::Resolved(self.answer()?),
                1 => Outcome::Failed(self.diagnostic()?),
                2 => Outcome::Unrecorded,
                _ => return None,
            },
        })
    }

    fn unit_records(&mut self) -> Option<UnitRecords> {
        Some(UnitRecords {
            unit: self.unit_ref()?,
            files: self.list(|r| {
                Some(FileRecord {
                    path: r.str()?,
                    statements: r.list(|r| {
                        let range = r.span()?;
                        let nested = u16::try_from(r.u32()?).ok()?;
                        let kind = match r.u8()? {
                            0 => StatementKind::Declaration,
                            1 => StatementKind::Directive,
                            2 => StatementKind::Load(r.u32()?),
                            4 => StatementKind::Checked,
                            3 => StatementKind::Scope(match r.u8()? {
                                0 => ScopeStatement::File,
                                1 => ScopeStatement::Export,
                                2 => ScopeStatement::Module,
                                _ => return None,
                            }),
                            _ => return None,
                        };
                        let stub = if r.bool()? {
                            let name = r.str()?;
                            let mut at = [0u32; 6];

                            for v in &mut at {
                                *v = r.u32()?;
                            }

                            let newline = r.bool()?;
                            let mut context = [0u16; 3];

                            for v in &mut context {
                                *v = u16::try_from(r.u32()?).ok()?;
                            }

                            Some(crate::parser::StubShape {
                                name,
                                name_start: at[0],
                                name_end: at[1],
                                start: at[2],
                                end: at[3],
                                value_start: at[4],
                                value_end: at[5],
                                newline,
                                context,
                            })
                        } else {
                            None
                        };

                        Some(StatementRecord {
                            range,
                            kind,
                            nested,
                            stub,
                        })
                    })?,
                })
            })?,
            entities: self.list(In::entity)?,
            nested_types: self.list(|r| Some((r.list(In::str)?, r.type_record()?)))?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{decode, encode};
    use crate::parser::StubShape;
    use crate::sema::unit_cache::records::{
        FileRecord, ScopeStatement, SpanRecord, StatementKind, StatementRecord, UnitRecords,
        UnitRef,
    };

    /// Every kind of statement a unit holds, with and without a stub, reads back as written.
    #[test]
    fn every_kind_of_statement_reads_back() {
        let range = SpanRecord {
            file: 0,
            start: 3,
            end: 40,
        };
        let stub = StubShape {
            name: "N".into(),
            name_start: 3,
            name_end: 4,
            start: 3,
            end: 40,
            value_start: 8,
            value_end: 39,
            newline: true,
            context: [1, 0, 1],
        };
        let kinds = [
            (StatementKind::Declaration, Some(stub)),
            (StatementKind::Declaration, None),
            (StatementKind::Directive, None),
            (StatementKind::Checked, None),
            (StatementKind::Load(2), None),
            (StatementKind::Scope(ScopeStatement::Module), None),
        ];
        let records = UnitRecords {
            unit: UnitRef {
                path: "M/module.jai".into(),
                params: Vec::new(),
            },
            files: vec![FileRecord {
                path: "module.jai".into(),
                statements: kinds
                    .into_iter()
                    .map(|(kind, stub)| StatementRecord {
                        range,
                        kind,
                        nested: 1,
                        stub,
                    })
                    .collect(),
            }],
            entities: Vec::new(),
            nested_types: Vec::new(),
        };

        assert_eq!(decode(&encode(&records)), Some(records));
    }
}
