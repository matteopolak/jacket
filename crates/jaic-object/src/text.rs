//! A sink that writes assembly text (`.s`) instead of an object file.
//!
//! The C driver assembles the file with the system assembler, so tests can run code, and check
//! the binary writers against an independent assembler, before any binary writer exists. Data
//! is written as `.byte` runs with the relocated fields replaced by `.quad sym+addend`-style
//! directives; code arrives as text through [`AsmSink::raw`].
//!
//! For wasm the sections and declarations are those of LLVM's wasm assembler: each function
//! symbol given a signature gets a `.functype`, and `__stack_pointer` and
//! `__indirect_function_table` are declared.
//!
//! Offsets: `append` and `append_zero` return byte offsets. `raw` takes one position per call
//! (the text has no known size), so a section holds either bytes or raw text, and `define` at the
//! position `raw` returned puts the label before that text.
use std::borrow::Cow;
use std::fmt::Write;
use std::path::Path;

use crate::{
    Binding, Format, ObjectError, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionId,
    SectionKind, SymId, SymKind, WasmTy,
};

/// An assembler name for `name` on `spec`'s format: the format's decoration (a leading underscore
/// on Mach-O) and quotes when the name has characters a bare symbol cannot.
///
/// ```
/// use jaic_object::text::asm_name;
/// use jaic_object::{Format, Machine, ObjectSpec};
///
/// let elf = ObjectSpec {
///     format: Format::Elf,
///     machine: Machine::X64,
///     macos_min: None,
///     function_sections: false,
/// };
/// assert_eq!(asm_name(&elf, "main.1f"), "main.1f");
/// assert_eq!(asm_name(&elf, "operator+"), "\"operator+\"");
/// ```
pub fn asm_name<'n>(spec: &ObjectSpec, name: &'n str) -> Cow<'n, str> {
    let decorate = spec.format == Format::MachO;
    let plain = !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'$'));

    if plain && !decorate {
        return Cow::Borrowed(name);
    }

    let mut out = String::with_capacity(name.len() + 3);

    if !plain {
        out.push('"');
    }

    if decorate {
        out.push('_');
    }

    for c in name.chars() {
        if plain {
            out.push(c);
        } else if matches!(c, '"' | '\\') {
            out.push('\\');
            out.push(c);
        } else {
            out.push(c);
        }
    }

    if !plain {
        out.push('"');
    }

    Cow::Owned(out)
}

enum Item {
    Bytes {
        at: u64,
        data: Vec<u8>,
    },
    Zero {
        at: u64,
        size: u64,
    },
    Raw {
        at: u64,
        text: String,
    },
}

impl Item {
    fn at(&self) -> u64 {
        match self {
            Item::Bytes {
                at, ..
            }
            | Item::Zero {
                at, ..
            }
            | Item::Raw {
                at, ..
            } => *at,
        }
    }
}

struct Section {
    header: String,
    code: bool,
    align: u32,
    len: u64,
    items: Vec<Item>,
    defs: Vec<(u64, SymId, u64)>,
    relocs: Vec<(u64, RelocKind, RelocTarget, i64)>,
}

enum Names<'a> {
    One(String),
    Run(crate::SymbolNames<'a>),
}

struct Run<'a> {
    base: u32,
    count: u32,
    kind: SymKind,
    binding: Binding,
    names: Names<'a>,
}

/// An [`ObjectSink`] that writes GNU assembler text.
pub struct AsmSink<'a> {
    spec: ObjectSpec,
    sections: Vec<Section>,
    runs: Vec<Run<'a>>,
    next_sym: u32,
    /// Wasm: the signature of each function symbol given one, as `(a, b) -> (c)`.
    signatures: Vec<(SymId, String)>,
    /// Wasm: the module each imported function symbol given one comes from.
    import_modules: Vec<(SymId, String)>,
    /// Wasm: the functions the linked module exports.
    exports: Vec<SymId>,
}

impl<'a> AsmSink<'a> {
    /// A sink for `spec`; only ELF, Mach-O and COFF section syntax is known.
    pub fn new(spec: ObjectSpec) -> Self {
        Self {
            spec,
            sections: Vec::new(),
            runs: Vec::new(),
            next_sym: 0,
            signatures: Vec::new(),
            import_modules: Vec::new(),
            exports: Vec::new(),
        }
    }

    fn run_of(&self, sym: SymId) -> &Run<'a> {
        let at = self.runs.partition_point(|r| r.base <= sym.0) - 1;

        &self.runs[at]
    }

    fn raw_name(&self, sym: SymId) -> String {
        let run = self.run_of(sym);
        let mut name = String::new();

        match &run.names {
            Names::One(n) => name.push_str(n),
            Names::Run(f) => f(sym.0 - run.base, &mut name),
        }

        name
    }

    fn name(&self, sym: SymId) -> String {
        asm_name(&self.spec, &self.raw_name(sym)).into_owned()
    }

    fn header(&self, kind: SectionKind<'_>) -> (String, bool) {
        if self.spec.format == Format::Wasm {
            return wasm_header(kind);
        }

        let elf = self.spec.format != Format::MachO && self.spec.format != Format::Coff;
        let macho = self.spec.format == Format::MachO;
        let (name, flags, code): (String, &str, bool) = match (kind, macho, elf) {
            (SectionKind::Text, true, _) => {
                ("__TEXT,__text,regular,pure_instructions".into(), "", true)
            }
            (SectionKind::Text, _, true) => (".text".into(), "\"ax\",@progbits", true),
            (SectionKind::Text, ..) => (".text".into(), "\"xr\"", true),
            (SectionKind::ReadOnly, true, _) => ("__TEXT,__const".into(), "", false),
            (SectionKind::ReadOnly, _, true) => (".rodata".into(), "\"a\",@progbits", false),
            (SectionKind::ReadOnly, ..) => (".rdata".into(), "\"dr\"", false),
            (SectionKind::ReadOnlyRelocated, true, _) => ("__DATA,__const".into(), "", false),
            (SectionKind::ReadOnlyRelocated, _, true) => {
                (".data.rel.ro".into(), "\"aw\",@progbits", false)
            }
            (SectionKind::ReadOnlyRelocated, ..) => (".rdata".into(), "\"dr\"", false),
            (SectionKind::Data, true, _) => ("__DATA,__data".into(), "", false),
            (SectionKind::Data, _, true) => (".data".into(), "\"aw\",@progbits", false),
            (SectionKind::Data, ..) => (".data".into(), "\"dw\"", false),
            (SectionKind::Bss, true, _) => ("__DATA,__bss".into(), "", false),
            (SectionKind::Bss, _, true) => (".bss".into(), "\"aw\",@nobits", false),
            (SectionKind::Bss, ..) => (".bss".into(), "\"bw\"", false),
            (SectionKind::Dwarf(n), true, _) => (format!("__DWARF,__debug_{n}"), "", false),
            (SectionKind::Dwarf("str"), _, true) => {
                (".debug_str".into(), "\"MS\",@progbits,1", false)
            }
            (SectionKind::Dwarf(n), _, true) => (format!(".debug_{n}"), "\"\",@progbits", false),
            (SectionKind::Dwarf(n), ..) => (format!(".debug_{n}"), "\"dr\"", false),
            (
                SectionKind::Named {
                    name,
                    code,
                    writable,
                },
                true,
                _,
            ) => (format!("__DATA,{name}"), "", code && !writable),
            (
                SectionKind::Named {
                    name,
                    code,
                    writable,
                },
                _,
                true,
            ) => {
                let flags = match (code, writable) {
                    (true, true) => "\"awx\",@progbits",
                    (true, false) => "\"ax\",@progbits",
                    (false, true) => "\"aw\",@progbits",
                    (false, false) => "\"a\",@progbits",
                };

                (name.to_string(), flags, code)
            }
            (
                SectionKind::Named {
                    name,
                    code,
                    ..
                },
                ..,
            ) => (name.to_string(), "\"dr\"", code),
            (other, _, true) => {
                let name = match other {
                    SectionKind::EhFrame => ".eh_frame",
                    SectionKind::Pdata => ".pdata",
                    SectionKind::Xdata => ".xdata",
                    SectionKind::CompactUnwind => "__compact_unwind",
                    SectionKind::CodeViewSymbols => ".debug$S",
                    SectionKind::CodeViewTypes => ".debug$T",
                    _ => ".drectve",
                };

                (name.into(), "\"a\",@progbits", false)
            }
            (other, ..) => {
                let name = match other {
                    SectionKind::EhFrame => "__TEXT,__eh_frame",
                    SectionKind::CompactUnwind => "__LD,__compact_unwind",
                    SectionKind::Pdata => ".pdata",
                    SectionKind::Xdata => ".xdata",
                    SectionKind::CodeViewSymbols => ".debug$S",
                    SectionKind::CodeViewTypes => ".debug$T",
                    _ => ".drectve",
                };

                (
                    name.into(),
                    if macho {
                        ""
                    } else {
                        "\"dr\""
                    },
                    false,
                )
            }
        };
        let line = if flags.is_empty() {
            format!(".section {name}")
        } else {
            format!(".section {name},{flags}")
        };

        (line, code)
    }

    /// The assembly text of everything appended so far.
    ///
    /// # Panics
    /// When a relocation names a local symbol that was never defined; [`ObjectSink::finish`]
    /// reports that as an error instead.
    pub fn text(&self) -> String {
        self.render().expect("every relocated symbol is defined")
    }

    fn defined_somewhere(&self, sym: SymId) -> bool {
        self.sections
            .iter()
            .any(|s| s.defs.iter().any(|d| d.1 == sym))
    }

    fn render(&self) -> Result<String, ObjectError> {
        let mut out = String::new();
        let elf = self.spec.format == Format::Elf;

        if self.spec.format == Format::Wasm {
            let ptr = if self.spec.machine == crate::Machine::Wasm64 {
                "i64"
            } else {
                "i32"
            };

            let _ = writeln!(out, ".globaltype __stack_pointer, {ptr}");

            out.push_str(".tabletype __indirect_function_table, funcref\n");

            for (sym, sig) in &self.signatures {
                let _ = writeln!(out, ".functype {} {sig}", self.name(*sym));
            }

            for (sym, module) in &self.import_modules {
                let name = self.name(*sym);

                let _ = writeln!(out, ".import_module {name}, {module}");
                let _ = writeln!(out, ".import_name {name}, {name}");
            }

            for sym in &self.exports {
                let name = self.name(*sym);

                let _ = writeln!(out, ".export_name {name}, {name}");
            }
        }

        // COFF keeps a symbol that `.globl` names though nothing refers to it, and the linker then
        // asks for the unused import. A referenced one needs no directive.
        let defined: std::collections::BTreeSet<u32> = match self.spec.format {
            Format::Coff => self
                .sections
                .iter()
                .flat_map(|s| s.defs.iter().map(|d| d.1.0))
                .collect(),
            _ => std::collections::BTreeSet::new(),
        };

        for run in &self.runs {
            let Names::One(_) = run.names else {
                continue;
            };
            let name = self.name(SymId(run.base));

            if self.spec.format == Format::Coff
                && run.binding != Binding::Weak
                && !defined.contains(&run.base)
            {
                continue;
            }

            if self.spec.format == Format::Wasm
                && (name == "__stack_pointer" || name == "__indirect_function_table")
            {
                continue;
            }

            match run.binding {
                Binding::Local => {}
                Binding::Global => {
                    let _ = writeln!(out, ".globl {name}");
                }
                Binding::Hidden if elf => {
                    let _ = writeln!(out, ".globl {name}");
                    let _ = writeln!(out, ".hidden {name}");
                }
                Binding::Hidden if self.spec.format == Format::Coff => {
                    // COFF has no visibility: a hidden symbol is a global one.
                    let _ = writeln!(out, ".globl {name}");
                }
                Binding::Hidden => {
                    let _ = writeln!(out, ".private_extern {name}");
                }
                Binding::Weak => {
                    let _ = writeln!(out, ".weak {name}");
                }
            }
        }

        for section in &self.sections {
            self.render_section(section, &mut out)?;
        }

        if elf {
            out.push_str(".section .note.GNU-stack,\"\",@progbits\n");
        }

        Ok(out)
    }

    fn render_section(&self, s: &Section, out: &mut String) -> Result<(), ObjectError> {
        let _ = writeln!(out, "{}", s.header);

        if s.align > 1 {
            let _ = writeln!(out, ".p2align {}", s.align.trailing_zeros());
        }

        let mut defs = s.defs.clone();

        defs.sort_by_key(|d| d.0);
        let mut relocs = s.relocs.clone();

        relocs.sort_by_key(|r| r.0);
        let (mut d, mut r) = (0, 0);
        let label = |upto: u64, out: &mut String, d: &mut usize| {
            while *d < defs.len() && defs[*d].0 <= upto {
                let (_, sym, size) = defs[*d];
                let name = self.name(sym);
                let kind = self.run_of(sym).kind;

                let wasm = self.spec.format == Format::Wasm;

                if self.spec.format == Format::Elf || wasm {
                    let ty = if kind == SymKind::Func {
                        "function"
                    } else {
                        "object"
                    };

                    let _ = writeln!(out, ".type {name},@{ty}");
                }

                let _ = writeln!(out, "{name}:");

                // A wasm function's size is its body's; only data says one.
                if size > 0 && (self.spec.format == Format::Elf || wasm && kind == SymKind::Data) {
                    let _ = writeln!(out, ".size {name}, {size}");
                }

                *d += 1;
            }
        };

        // The end of the last item, to pad up to the next one's alignment.
        let mut filled = 0u64;

        for item in &s.items {
            let at = item.at();

            if !matches!(item, Item::Raw { .. }) && at > filled {
                let _ = writeln!(out, ".zero {}", at - filled);
            }

            match item {
                Item::Raw {
                    text, ..
                } => {
                    label(at, out, &mut d);
                    out.push_str(text);

                    if !text.ends_with('\n') {
                        out.push('\n');
                    }
                }
                Item::Zero {
                    size, ..
                } => {
                    // Cut where a symbol is defined inside, so its label lands there.
                    let end = at + size;
                    let mut pos = at;

                    label(pos, out, &mut d);

                    if *size == 0 {
                        let _ = writeln!(out, ".zero 0");
                    }

                    while pos < end {
                        let stop = defs.get(d).map_or(end, |def| def.0.clamp(pos + 1, end));

                        let _ = writeln!(out, ".zero {}", stop - pos);

                        pos = stop;

                        if pos < end {
                            label(pos, out, &mut d);
                        }
                    }

                    filled = end;
                }
                Item::Bytes {
                    data, ..
                } => {
                    let end = at + data.len() as u64;
                    let mut pos = at;

                    while pos < end {
                        label(pos, out, &mut d);

                        // A relocated field starts here.
                        if r < relocs.len() && relocs[r].0 == pos {
                            let (_, kind, target, addend) = relocs[r];
                            let width = self.write_reloc(out, kind, target, addend)?;

                            pos += width;
                            r += 1;

                            continue;
                        }

                        let mut stop = end;

                        if d < defs.len() && defs[d].0 > pos {
                            stop = stop.min(defs[d].0);
                        }

                        if r < relocs.len() && relocs[r].0 > pos {
                            stop = stop.min(relocs[r].0);
                        }

                        out.push_str(".byte ");

                        for (i, b) in data[(pos - at) as usize..(stop - at) as usize]
                            .iter()
                            .enumerate()
                        {
                            if i > 0 {
                                out.push(',');
                            }

                            let _ = write!(out, "{b}");
                        }

                        out.push('\n');
                        pos = stop;
                    }

                    filled = end;
                }
            }
        }

        label(u64::MAX, out, &mut d);
        Ok(())
    }

    fn write_reloc(
        &self,
        out: &mut String,
        kind: RelocKind,
        target: RelocTarget,
        addend: i64,
    ) -> Result<u64, ObjectError> {
        let name = match target {
            RelocTarget::Sym(sym) => {
                let run = self.run_of(sym);

                if run.binding == Binding::Local && !self.defined_somewhere(sym) {
                    return Err(ObjectError::Undefined(self.raw_name(sym)));
                }

                self.name(sym)
            }
            RelocTarget::Section(_) => {
                return Err(ObjectError::NoRelocation {
                    kind,
                    format: self.spec.format,
                    machine: self.spec.machine,
                });
            }
        };
        let plus = if addend == 0 {
            String::new()
        } else {
            format!("{addend:+}")
        };

        match kind {
            RelocKind::Abs64 => {
                let _ = writeln!(out, ".quad {name}{plus}");
                Ok(8)
            }
            RelocKind::Abs32 => {
                let _ = writeln!(out, ".long {name}{plus}");
                Ok(4)
            }
            RelocKind::Rel32 => {
                let _ = writeln!(out, ".long {name}{plus}-.");
                Ok(4)
            }
            RelocKind::CoffImageRel32 if self.spec.format == Format::Coff => {
                let _ = writeln!(out, ".rva {name}{plus}");
                Ok(4)
            }
            RelocKind::CoffSecRel32 if self.spec.format == Format::Coff => {
                let _ = writeln!(out, ".secrel32 {name}{plus}");
                Ok(4)
            }
            RelocKind::CoffSection16 if self.spec.format == Format::Coff => {
                let _ = writeln!(out, ".secidx {name}{plus}");
                Ok(2)
            }
            _ => Err(ObjectError::NoRelocation {
                kind,
                format: self.spec.format,
                machine: self.spec.machine,
            }),
        }
    }
}

impl<'a> ObjectSink<'a> for AsmSink<'a> {
    fn spec(&self) -> &ObjectSpec {
        &self.spec
    }

    fn section(&mut self, kind: SectionKind<'_>, align: u32) -> SectionId {
        let (header, code) = self.header(kind);

        if let Some(i) = self.sections.iter().position(|s| s.header == header) {
            self.sections[i].align = self.sections[i].align.max(align);
            return SectionId(i as u32);
        }

        self.sections.push(Section {
            header,
            code,
            align,
            len: 0,
            items: Vec::new(),
            defs: Vec::new(),
            relocs: Vec::new(),
        });
        SectionId(self.sections.len() as u32 - 1)
    }

    fn append(&mut self, section: SectionId, bytes: &[u8], align: u32) -> u64 {
        let s = &mut self.sections[section.0 as usize];

        s.align = s.align.max(align);
        let at = s.len.next_multiple_of(u64::from(align.max(1)));

        s.items.push(Item::Bytes {
            at,
            data: bytes.to_vec(),
        });
        s.len = at + bytes.len() as u64;
        at
    }

    fn section_len(&self, section: SectionId) -> Option<u64> {
        Some(self.sections[section.0 as usize].len)
    }

    fn append_zero(&mut self, section: SectionId, size: u64, align: u32) -> u64 {
        let s = &mut self.sections[section.0 as usize];

        s.align = s.align.max(align);
        let at = s.len.next_multiple_of(u64::from(align.max(1)));

        s.items.push(Item::Zero {
            at,
            size,
        });
        s.len = at + size;
        at
    }

    fn raw(&mut self, section: SectionId, text: &str) -> Result<u64, ObjectError> {
        let s = &mut self.sections[section.0 as usize];
        let at = s.len;

        debug_assert!(s.code, "assembly text goes in a code section");
        s.items.push(Item::Raw {
            at,
            text: text.to_string(),
        });
        s.len += 1;
        Ok(at)
    }

    fn symbol(&mut self, name: &str, binding: Binding, kind: SymKind) -> SymId {
        let id = self.next_sym;

        self.next_sym += 1;
        self.runs.push(Run {
            base: id,
            count: 1,
            kind,
            binding,
            names: Names::One(name.to_string()),
        });
        SymId(id)
    }

    fn local_symbols(&mut self, count: u32, kind: SymKind, name: crate::SymbolNames<'a>) -> SymId {
        let id = self.next_sym;

        self.next_sym += count;
        self.runs.push(Run {
            base: id,
            count,
            kind,
            binding: Binding::Local,
            names: Names::Run(name),
        });
        SymId(id)
    }

    fn define(&mut self, sym: SymId, section: SectionId, offset: u64, size: u64) {
        debug_assert!(self.run_of(sym).count > 0);
        self.sections[section.0 as usize]
            .defs
            .push((offset, sym, size));
    }

    fn reloc(
        &mut self,
        section: SectionId,
        offset: u64,
        kind: RelocKind,
        target: RelocTarget,
        addend: i64,
    ) {
        self.sections[section.0 as usize]
            .relocs
            .push((offset, kind, target, addend));
    }

    fn wasm_signature(&mut self, sym: SymId, params: &[WasmTy], results: &[WasmTy]) {
        let list = |tys: &[WasmTy]| {
            tys.iter()
                .map(|t| match t {
                    WasmTy::I32 => "i32",
                    WasmTy::I64 => "i64",
                    WasmTy::F32 => "f32",
                    WasmTy::F64 => "f64",
                })
                .collect::<Vec<_>>()
                .join(", ")
        };

        self.signatures
            .push((sym, format!("({}) -> ({})", list(params), list(results))));
    }

    fn wasm_import_module(&mut self, sym: SymId, module: &str) {
        self.import_modules.push((sym, module.to_string()));
    }

    fn wasm_export(&mut self, sym: SymId) {
        self.exports.push(sym);
    }

    fn finish(self: Box<Self>, path: &Path) -> Result<(), ObjectError> {
        let text = self.render()?;

        std::fs::write(path, text).map_err(|source| ObjectError::Io {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// The section line of `kind` in LLVM's wasm assembler, and whether it holds code.
fn wasm_header(kind: SectionKind<'_>) -> (String, bool) {
    let (name, code): (String, bool) = match kind {
        SectionKind::Text => (".text".into(), true),
        SectionKind::ReadOnly | SectionKind::ReadOnlyRelocated => (".rodata".into(), false),
        SectionKind::Data => (".data".into(), false),
        SectionKind::Bss => (".bss".into(), false),
        SectionKind::Dwarf(n) => (format!(".debug_{n}"), false),
        SectionKind::Named {
            name,
            code,
            ..
        } => (name.to_string(), code),
        SectionKind::CodeViewSymbols
        | SectionKind::CodeViewTypes
        | SectionKind::EhFrame
        | SectionKind::Pdata
        | SectionKind::Xdata
        | SectionKind::CompactUnwind
        | SectionKind::Directives => (".custom_section.unused".into(), false),
    };

    (format!(".section {name},\"\",@"), code)
}
