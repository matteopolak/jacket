//! The wasm object writer (part O4): an `ObjectSink` that writes a relocatable wasm module as
//! the WebAssembly tool-conventions "Linking" and "Object File" documents describe, for `wasm32`
//! and `wasm64`.
//!
//! How the sink's model maps onto a module:
//!
//! - **Functions.** The text section is the code section. One `append` to it followed by
//!   `define(Func)` over exactly that range is one function; the appended bytes are the function
//!   body *without* its size prefix (the locals vector, the expression and the final `end`), the
//!   writer adds the size. Text takes no alignment padding, and every byte of it must be inside a
//!   defined function. A function's type comes from [`ObjectSink::wasm_signature`].
//! - **Imports.** The memory is imported as `env.__linear_memory`. An undefined function symbol
//!   that a relocation uses becomes a function import named after the symbol, from `env` or from
//!   the module given to [`ObjectSink::wasm_import_module`]. A symbol named `__stack_pointer`
//!   is the imported mutable global of that name and one named `__indirect_function_table` is
//!   the imported table, whatever their [`SymKind`]; the table is also imported (with a symbol
//!   the writer makes) when a table-index relocation is present.
//! - **Data.** `ReadOnly`, `ReadOnlyRelocated`, `Data`, `Bss` and non-code `Named` sections hold
//!   data. Each is cut into segments at the offsets where a data symbol is defined, so every
//!   defined data symbol starts a segment; one wasm data section carries all of them, and the
//!   segment info records name, alignment and flags. A relocation against a data section is
//!   re-aimed at a symbol the writer makes for the segment holding the addend.
//! - **Custom sections.** `Dwarf(name)` is the custom section `.debug_<name>`; a relocation
//!   against it is against a section symbol, and `reloc.<section>` carries its fixups.
//! - **Relocations.** Fields are fixed-width: the writer overwrites a LEB field with the
//!   padded form (5 bytes, 10 for the 64-bit kinds; the real index for function and type
//!   indices, zero otherwise) and leaves an `I32`/`I64` field zero. Section-relative ones have
//!   their offsets mapped to the code and data section payloads. A reloc against the text
//!   section becomes a function-offset one against the function holding the addend.
//! - **Exports.** A defined function given to [`ObjectSink::wasm_export`] has the exported
//!   flag, so the linker exports it under its name.
//! - **What is not written.** The `name`, `producers` and `target_features` sections, start,
//!   export, global and element sections: the linker makes those.
//!
//! Section bytes are spooled to files under the scratch directory, as the ELF writer does; the
//! relocation records are kept in memory.
#![allow(
    clippy::disallowed_methods,
    reason = "a wasm module's fixed-width fields are little-endian"
)]

mod plan;
mod write;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    Binding, Machine, ObjectError, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionId,
    SectionKind, SymId, SymKind, SymbolNames, WasmTy,
};

const NONE: u32 = u32::MAX;
const SYM_WEAK: u32 = 0x1;
const SYM_LOCAL: u32 = 0x2;
const SYM_HIDDEN: u32 = 0x4;
const SYM_UNDEFINED: u32 = 0x10;
const SYM_EXPORTED: u32 = 0x20;
const SYM_EXPLICIT_NAME: u32 = 0x40;
const SYM_NO_STRIP: u32 = 0x80;
const KIND_FUNC: u8 = 0;
const KIND_DATA: u8 = 1;
const KIND_GLOBAL: u8 = 2;
const KIND_SECTION: u8 = 3;
const KIND_TABLE: u8 = 5;
const STACK_POINTER: &str = "__stack_pointer";
const FUNCTION_TABLE: &str = "__indirect_function_table";

static NEXT_TAG: AtomicU64 = AtomicU64::new(0);

/// A file under the scratch directory that bytes are appended to; removed when dropped.
struct Spool {
    path: PathBuf,
    writer: Option<BufWriter<File>>,
    created: bool,
}

impl Spool {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            writer: None,
            created: false,
        }
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }

        if self.writer.is_none() {
            self.writer = Some(BufWriter::new(File::create(&self.path)?));
            self.created = true;
        }

        self.writer.as_mut().expect("opened above").write_all(bytes)
    }

    fn zeros(&mut self, mut n: u64) -> io::Result<()> {
        const Z: [u8; 4096] = [0; 4096];

        while n > 0 {
            let k = n.min(Z.len() as u64) as usize;

            self.write(&Z[..k])?;
            n -= k as u64;
        }

        Ok(())
    }

    fn seal(&mut self) -> io::Result<()> {
        match self.writer.take() {
            Some(mut w) => w.flush(),
            None => Ok(()),
        }
    }

    fn reader(&self) -> io::Result<Option<BufReader<File>>> {
        if self.created {
            Ok(Some(BufReader::new(File::open(&self.path)?)))
        } else {
            Ok(None)
        }
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        self.writer = None;

        if self.created {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn io_err(path: &Path) -> impl Fn(io::Error) -> ObjectError + '_ {
    move |source| ObjectError::Io {
        path: path.to_path_buf(),
        source,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Code,
    Data,
    Custom,
    /// A section kind a wasm module cannot have; `finish` says so.
    Bad,
}

struct Sec {
    name: String,
    role: Role,
    align: u64,
    len: u64,
    data: Spool,
    recs: Vec<Rec>,
}

#[derive(Clone, Copy)]
struct Rec {
    off: u64,
    addend: i64,
    kind: RelocKind,
    target: RelocTarget,
}

#[derive(Clone, Copy)]
struct Def {
    sec: u32,
    off: u64,
    size: u64,
}

#[derive(Clone, Copy)]
struct Sig {
    start: u32,
    params: u32,
    results: u32,
}

enum Names<'a> {
    One {
        start: u32,
        len: u32,
    },
    Run(SymbolNames<'a>),
}

struct Run<'a> {
    base: u32,
    count: u32,
    kind: SymKind,
    binding: Binding,
    names: Names<'a>,
}

fn uleb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7f) as u8;

        v >>= 7;

        if v == 0 {
            out.push(b);
            return;
        }

        out.push(b | 0x80);
    }
}

fn uleb_len(v: u64) -> u64 {
    let bits = 64 - (v | 1).leading_zeros();

    u64::from(bits.div_ceil(7))
}

fn sleb(out: &mut Vec<u8>, mut v: i64) {
    loop {
        let b = (v & 0x7f) as u8;

        v >>= 7;

        if (v == 0 && b & 0x40 == 0) || (v == -1 && b & 0x40 != 0) {
            out.push(b);
            return;
        }

        out.push(b | 0x80);
    }
}

/// `v` as an unsigned LEB128 of exactly `width` bytes.
fn padded(v: u64, width: usize) -> Vec<u8> {
    (0..width)
        .map(|i| {
            let b = ((v >> (7 * i)) & 0x7f) as u8;

            if i + 1 < width {
                b | 0x80
            } else {
                b
            }
        })
        .collect()
}

fn name_bytes(out: &mut Vec<u8>, name: &str) {
    uleb(out, name.len() as u64);
    out.extend_from_slice(name.as_bytes());
}

fn val_ty(t: WasmTy) -> u8 {
    match t {
        WasmTy::I32 => 0x7f,
        WasmTy::I64 => 0x7e,
        WasmTy::F32 => 0x7d,
        WasmTy::F64 => 0x7c,
    }
}

/// What a symbol is, which fixes which relocations may name it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Func,
    Data,
    Global,
    Table,
}

/// Where a relocation points once a section target is turned into a symbol.
#[derive(Clone, Copy)]
enum Target {
    Sym(u32),
    Custom(u32),
    Seg(u32),
}

#[derive(Clone, Copy)]
enum Addend {
    No,
    W32,
    W64,
}

/// The wasm relocation for one `RelocKind` on a target: `ty` is the type number, `width` the
/// bytes of the field, `index` says what the record's index names.
#[derive(Clone, Copy)]
struct Info {
    ty: u8,
    width: u8,
    addend: Addend,
    type_index: bool,
}

struct Func {
    sym: u32,
    start: u64,
    len: u64,
}

struct Seg {
    sec: u32,
    start: u64,
    len: u64,
    align_log2: u32,
}

#[derive(Clone, Copy)]
enum Entry {
    Sym(u32),
    Section(u32),
    Seg(u32),
    Table,
}

/// One wasm section of the output, in file order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Type,
    Import,
    Function,
    Code,
    Data,
    Custom(u32),
    RelocCode,
    RelocData,
    RelocCustom(u32),
    Linking,
}

/// The layout: everything `finish` decides before writing a byte.
#[derive(Default)]
struct Plan {
    funcs: Vec<Func>,
    body_off: Vec<u64>,
    code_len: u64,
    segs: Vec<Seg>,
    first_seg: Vec<u32>,
    seg_off: Vec<u64>,
    data_len: u64,
    class: Vec<Option<Class>>,
    used: Vec<bool>,
    sym_index: Vec<u32>,
    func_index: Vec<u32>,
    imports: Vec<u32>,
    entries: Vec<Entry>,
    sec_sym: Vec<u32>,
    seg_sym: Vec<u32>,
    table_sym: u32,
    need_table: bool,
    need_sp: bool,
    types: Vec<Vec<u8>>,
    sym_type: BTreeMap<u32, u32>,
    parts: Vec<Part>,
}

/// The wasm writer.
pub(crate) struct WasmSink<'a> {
    spec: ObjectSpec,
    dir: PathBuf,
    tag: String,
    secs: Vec<Sec>,
    names: String,
    runs: Vec<Run<'a>>,
    next_sym: u32,
    defs: Vec<Def>,
    sigs: Vec<Option<Sig>>,
    sig_pool: Vec<u8>,
    modules: BTreeMap<u32, String>,
    /// Functions the linked module exports.
    exports: std::collections::BTreeSet<u32>,
    error: Option<ObjectError>,
}

impl<'a> WasmSink<'a> {
    /// A writer for `spec`, spooling under `scratch`.
    ///
    /// # Errors
    /// When the machine is not `Wasm32` or `Wasm64`, or the scratch directory cannot be made.
    pub(crate) fn new(spec: ObjectSpec, scratch: &Path) -> Result<Self, ObjectError> {
        if !matches!(spec.machine, Machine::Wasm32 | Machine::Wasm64) {
            return Err(ObjectError::Missing {
                what: format!("wasm objects for {:?} are not written", spec.machine),
            });
        }

        std::fs::create_dir_all(scratch).map_err(io_err(scratch))?;
        let tag = format!(
            "jaic-wasm-{}-{}",
            std::process::id(),
            NEXT_TAG.fetch_add(1, Ordering::Relaxed)
        );

        Ok(Self {
            spec,
            dir: scratch.to_path_buf(),
            tag,
            secs: Vec::new(),
            names: String::new(),
            runs: Vec::new(),
            next_sym: 0,
            defs: Vec::new(),
            sigs: Vec::new(),
            sig_pool: Vec::new(),
            modules: BTreeMap::new(),
            exports: std::collections::BTreeSet::new(),
            error: None,
        })
    }

    fn is64(&self) -> bool {
        self.spec.machine == Machine::Wasm64
    }

    fn fail(&mut self, error: ObjectError) {
        if self.error.is_none() {
            self.error = Some(error);
        }
    }

    fn spooled(&mut self, section: SectionId, f: impl FnOnce(&mut Sec) -> io::Result<()>) {
        let s = &mut self.secs[section.0 as usize];
        let path = s.data.path.clone();

        if let Err(source) = f(s) {
            self.fail(ObjectError::Io {
                path,
                source,
            });
        }
    }

    fn pad_to(&mut self, section: SectionId, align: u32) -> u64 {
        let s = &mut self.secs[section.0 as usize];
        let align = u64::from(align.max(1));

        s.align = s.align.max(align);

        if s.role == Role::Code {
            return s.len;
        }

        let at = s.len.next_multiple_of(align);
        let gap = at - s.len;

        s.len = at;

        if gap > 0 {
            self.spooled(section, |s| s.data.zeros(gap));
        }

        at
    }

    fn run_of(&self, id: u32) -> &Run<'a> {
        &self.runs[self.runs.partition_point(|r| r.base <= id) - 1]
    }

    fn name_into(&self, id: u32, out: &mut String) {
        let run = self.run_of(id);

        match &run.names {
            Names::One {
                start,
                len,
            } => out.push_str(&self.names[*start as usize..(*start + *len) as usize]),
            Names::Run(f) => f(id - run.base, out),
        }
    }

    fn name_of(&self, id: u32) -> String {
        let mut s = String::new();

        self.name_into(id, &mut s);
        s
    }

    fn def(&self, sym: u32) -> Option<Def> {
        self.defs
            .get(sym as usize)
            .copied()
            .filter(|d| d.sec != NONE)
    }

    fn sig(&self, sym: u32) -> Option<(&[u8], &[u8])> {
        let s = self.sigs.get(sym as usize).copied().flatten()?;
        let at = s.start as usize;
        let mid = at + s.params as usize;

        Some((
            &self.sig_pool[at..mid],
            &self.sig_pool[mid..mid + s.results as usize],
        ))
    }

    fn missing(what: String) -> ObjectError {
        ObjectError::Missing {
            what,
        }
    }
}

impl<'a> ObjectSink<'a> for WasmSink<'a> {
    fn spec(&self) -> &ObjectSpec {
        &self.spec
    }

    fn section(&mut self, kind: SectionKind<'_>, align: u32) -> SectionId {
        let (name, role) = match kind {
            SectionKind::Text => (".text".to_string(), Role::Code),
            SectionKind::ReadOnly => (".rodata".into(), Role::Data),
            SectionKind::ReadOnlyRelocated => (".data.rel.ro".into(), Role::Data),
            SectionKind::Data => (".data".into(), Role::Data),
            SectionKind::Bss => (".bss".into(), Role::Data),
            SectionKind::Dwarf(n) => (format!(".debug_{n}"), Role::Custom),
            SectionKind::Named {
                name,
                code: false,
                ..
            } => (name.to_string(), Role::Data),
            SectionKind::Named {
                name,
                code: true,
                ..
            } => (name.to_string(), Role::Bad),
            SectionKind::CodeViewSymbols => (".debug$S".into(), Role::Bad),
            SectionKind::CodeViewTypes => (".debug$T".into(), Role::Bad),
            SectionKind::EhFrame => (".eh_frame".into(), Role::Bad),
            SectionKind::Pdata => (".pdata".into(), Role::Bad),
            SectionKind::Xdata => (".xdata".into(), Role::Bad),
            SectionKind::CompactUnwind => ("__compact_unwind".into(), Role::Bad),
            SectionKind::Directives => (".drectve".into(), Role::Bad),
        };

        if let Some(i) = self
            .secs
            .iter()
            .position(|s| s.name == name && s.role == role)
        {
            let s = &mut self.secs[i];

            s.align = s.align.max(u64::from(align));

            return SectionId(i as u32);
        }

        let n = self.secs.len();

        self.secs.push(Sec {
            name,
            role,
            align: u64::from(align.max(1)),
            len: 0,
            data: Spool::new(self.dir.join(format!("{}-{n}.bin", self.tag))),
            recs: Vec::new(),
        });
        SectionId(n as u32)
    }

    fn append(&mut self, section: SectionId, bytes: &[u8], align: u32) -> u64 {
        let at = self.pad_to(section, align);

        self.secs[section.0 as usize].len += bytes.len() as u64;
        self.spooled(section, |s| s.data.write(bytes));
        at
    }

    fn section_len(&self, section: SectionId) -> Option<u64> {
        Some(self.secs[section.0 as usize].len)
    }

    fn append_zero(&mut self, section: SectionId, size: u64, align: u32) -> u64 {
        let at = self.pad_to(section, align);

        self.secs[section.0 as usize].len += size;
        self.spooled(section, |s| s.data.zeros(size));
        at
    }

    fn symbol(&mut self, name: &str, binding: Binding, kind: SymKind) -> SymId {
        let id = self.next_sym;
        let start = self.names.len() as u32;

        self.names.push_str(name);
        self.next_sym += 1;
        self.runs.push(Run {
            base: id,
            count: 1,
            kind,
            binding,
            names: Names::One {
                start,
                len: name.len() as u32,
            },
        });
        SymId(id)
    }

    fn local_symbols(&mut self, count: u32, kind: SymKind, name: SymbolNames<'a>) -> SymId {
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
        let at = sym.0 as usize;

        if self.defs.len() <= at {
            self.defs.resize(
                at + 1,
                Def {
                    sec: NONE,
                    off: 0,
                    size: 0,
                },
            );
        }

        self.defs[at] = Def {
            sec: section.0,
            off: offset,
            size,
        };
    }

    fn reloc(
        &mut self,
        section: SectionId,
        offset: u64,
        kind: RelocKind,
        target: RelocTarget,
        addend: i64,
    ) {
        self.secs[section.0 as usize].recs.push(Rec {
            off: offset,
            addend,
            kind,
            target,
        });
    }

    fn wasm_signature(&mut self, sym: SymId, params: &[WasmTy], results: &[WasmTy]) {
        let at = sym.0 as usize;

        if self.sigs.len() <= at {
            self.sigs.resize(at + 1, None);
        }

        let start = self.sig_pool.len() as u32;

        self.sig_pool.extend(params.iter().map(|t| val_ty(*t)));
        self.sig_pool.extend(results.iter().map(|t| val_ty(*t)));
        self.sigs[at] = Some(Sig {
            start,
            params: params.len() as u32,
            results: results.len() as u32,
        });
    }

    fn wasm_import_module(&mut self, sym: SymId, module: &str) {
        self.modules.insert(sym.0, module.to_string());
    }

    fn wasm_export(&mut self, sym: SymId) {
        self.exports.insert(sym.0);
    }

    fn finish(mut self: Box<Self>, path: &Path) -> Result<(), ObjectError> {
        self.run_finish(path)
    }
}
