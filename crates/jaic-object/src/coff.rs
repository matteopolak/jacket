//! The COFF object writer (part O3): an `ObjectSink` for x86-64 and arm64 Windows that spools
//! section bytes and relocations to files under the scratch directory and lays the file out in
//! `finish`.
//!
//! The file is: header, section headers, then for each section its bytes and its relocation
//! table, the symbol table (a section symbol for every section, defined locals, then every global
//! that is defined or used) and the string table. Section names over 8 bytes (`.debug_info`,
//! `.debug$S` is short, `.debug_abbrev` is not) live in the string table and are written as `/N`.
//! A section with more than 65,535 relocations is flagged `IMAGE_SCN_LNK_NRELOC_OVFL` and carries
//! its real count in the first record.
//!
//! Relocations carry implicit addends: the writer stores them in the field (`A` for the absolute
//! kinds and the section-relative ones, `A + 4` for the pc-relative ones, whose value the linker
//! takes from the end of the field). A pc-relative reference from a section to a `Local` or
//! `Hidden` symbol defined in the same section is resolved here and writes no record. `adrp`,
//! `add`/`ldr` offsets and `b`/`bl` take no addend in COFF: a non-zero one is an error.
//!
//! Notes on the format. `Hidden` is `Global` (COFF has no visibility). A defined `Weak` symbol is
//! a weak external whose default is a global `.weak.NAME.default.FIRST` at the definition (`FIRST`
//! is the object's first defined global, so two objects do not both define the same default); an
//! undefined one falls back to the absolute address 0. `ObjectSpec::function_sections` is ignored. Both
//! `ReadOnly` and `ReadOnlyRelocated` are `.rdata`. There is no GOT in COFF: the GOT kinds have no
//! relocation (use an `__imp_` symbol and the plain kinds). More than 32,767 sections would need
//! the big-object format, which is not written.
//!
//! Written from the PE/COFF specification and the Arm64 section of the Windows ABI documents.
#![allow(
    clippy::disallowed_methods,
    reason = "a COFF object for x86-64 and arm64 is little-endian, so its fields are written as such"
)]

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    Binding, Machine, ObjectError, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionId,
    SectionKind, SymId, SymKind, SymbolNames,
};

const CODE: u32 = 0x20;
const INITIALIZED: u32 = 0x40;
const UNINITIALIZED: u32 = 0x80;
const LNK_INFO: u32 = 0x200;
const LNK_REMOVE: u32 = 0x800;
const NRELOC_OVFL: u32 = 0x0100_0000;
const DISCARDABLE: u32 = 0x0200_0000;
const EXECUTE: u32 = 0x2000_0000;
const READ: u32 = 0x4000_0000;
const WRITE: u32 = 0x8000_0000;

const CLASS_EXTERNAL: u8 = 2;
const CLASS_STATIC: u8 = 3;
const CLASS_WEAK_EXTERNAL: u8 = 105;
const SEARCH_ALIAS: u32 = 3;
const TYPE_FUNCTION: u16 = 0x20;
const ABSOLUTE: i16 = -1;
const MAX_SECTIONS: usize = 32767;
const SECTION_TARGET: u8 = 1;
const NONE: u32 = u32::MAX;
/// The size of the window the in-place patcher keeps of a section.
const WINDOW: u64 = 1 << 20;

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

    /// Flushes and closes the writer; the file can be read after this.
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

struct Sec {
    name: String,
    /// The characteristics without the alignment and the overflow flag.
    flags: u32,
    align: u64,
    len: u64,
    data: Spool,
    rel: Spool,
    /// Records spooled.
    rels: u64,
    /// Records the file keeps (those not resolved in place); set by `resolve`.
    kept: u64,
}

impl Sec {
    fn bss(&self) -> bool {
        self.flags & UNINITIALIZED != 0
    }
}

#[derive(Clone, Copy)]
struct Def {
    sec: u32,
    off: u64,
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

/// How a relocation's field is filled.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    /// Eight bytes holding the addend.
    Word64,
    /// Four bytes holding the addend.
    Word32,
    /// Four bytes holding the addend plus four (the value is taken from the field's end).
    PcRel32,
    /// Two bytes, no addend.
    Section16,
    /// The 26-bit word offset of `b`/`bl`, no addend.
    Branch26,
    /// `adrp` or the 12-bit offset of `add`/`ldr`, no addend.
    Instruction,
}

const FIELDS: [Field; 6] = [
    Field::Word64,
    Field::Word32,
    Field::PcRel32,
    Field::Section16,
    Field::Branch26,
    Field::Instruction,
];

/// One relocation as spooled: 24 bytes.
#[derive(Clone, Copy)]
struct Rec {
    off: u64,
    addend: i64,
    target: u32,
    ty: u16,
    field: u8,
    flags: u8,
}

impl Rec {
    fn bytes(self) -> [u8; 24] {
        let mut b = [0; 24];

        b[..8].copy_from_slice(&self.off.to_le_bytes());
        b[8..16].copy_from_slice(&self.addend.to_le_bytes());
        b[16..20].copy_from_slice(&self.target.to_le_bytes());
        b[20..22].copy_from_slice(&self.ty.to_le_bytes());
        b[22] = self.field;
        b[23] = self.flags;
        b
    }

    fn from_bytes(b: &[u8; 24]) -> Self {
        let u8s = |at: usize| <[u8; 8]>::try_from(&b[at..at + 8]).expect("8 bytes");

        Self {
            off: u64::from_le_bytes(u8s(0)),
            addend: i64::from_le_bytes(u8s(8)),
            target: u32::from_le_bytes([b[16], b[17], b[18], b[19]]),
            ty: u16::from_le_bytes([b[20], b[21]]),
            field: b[22],
            flags: b[23],
        }
    }

    fn field(self) -> Field {
        FIELDS[usize::from(self.field)]
    }

    fn sym_target(self) -> Option<u32> {
        (self.flags & SECTION_TARGET == 0).then_some(self.target)
    }
}

/// The COFF relocation type for `kind` and how its field is filled, or `None` when the machine
/// has none.
fn reloc_type(machine: Machine, kind: RelocKind) -> Option<(u16, Field)> {
    match machine {
        Machine::X64 => Some(match kind {
            RelocKind::Abs64 => (1, Field::Word64),
            RelocKind::Abs32 => (2, Field::Word32),
            RelocKind::CoffImageRel32 => (3, Field::Word32),
            RelocKind::Rel32 | RelocKind::X64Pc32 | RelocKind::X64Plt32 => (4, Field::PcRel32),
            RelocKind::CoffSection16 => (10, Field::Section16),
            RelocKind::CoffSecRel32 => (11, Field::Word32),
            _ => return None,
        }),
        Machine::A64 => Some(match kind {
            RelocKind::Abs32 => (1, Field::Word32),
            RelocKind::CoffImageRel32 => (2, Field::Word32),
            RelocKind::A64Call26 | RelocKind::A64Jump26 => (3, Field::Branch26),
            RelocKind::A64Page21 => (4, Field::Instruction),
            RelocKind::A64PageOff12 {
                scale: 1,
            } => (6, Field::Instruction),
            RelocKind::A64PageOff12 {
                scale: 2 | 4 | 8 | 16,
            } => (7, Field::Instruction),
            RelocKind::CoffSecRel32 => (8, Field::Word32),
            RelocKind::CoffSection16 => (13, Field::Section16),
            RelocKind::Abs64 => (14, Field::Word64),
            RelocKind::Rel32 => (17, Field::PcRel32),
            _ => return None,
        }),
        _ => None,
    }
}

/// What `resolve` writes into the section for one record.
enum Patch {
    Nothing,
    /// Overwrite the field (up to eight bytes).
    Set(usize, [u8; 8]),
    /// Or the word offset into the branch instruction.
    Branch(u32),
}

/// A read-modify-write view of a section file, one window at a time.
struct Patcher {
    file: File,
    start: u64,
    buf: Vec<u8>,
    dirty: bool,
    len: u64,
}

impl Patcher {
    fn open(path: &Path, len: u64) -> io::Result<Self> {
        Ok(Self {
            file: File::options().read(true).write(true).open(path)?,
            start: 0,
            buf: Vec::new(),
            dirty: false,
            len,
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.dirty {
            self.file.seek(SeekFrom::Start(self.start))?;
            self.file.write_all(&self.buf)?;
            self.dirty = false;
        }

        Ok(())
    }

    /// The `n` bytes at `off` (at most 8), in the window.
    fn bytes(&mut self, off: u64, n: usize) -> io::Result<&mut [u8]> {
        let inside = off >= self.start && off + n as u64 <= self.start + self.buf.len() as u64;

        if !inside {
            self.flush()?;
            self.start = off - off % WINDOW;
            let m = (WINDOW + 8).min(self.len - self.start) as usize;

            self.buf.resize(m, 0);
            self.file.seek(SeekFrom::Start(self.start))?;
            self.file.read_exact(&mut self.buf)?;
        }

        self.dirty = true;
        let at = (off - self.start) as usize;

        Ok(&mut self.buf[at..at + n])
    }
}

struct Wr {
    w: BufWriter<File>,
    pos: u64,
    path: PathBuf,
}

impl Wr {
    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.pos += bytes.len() as u64;
        self.w.write_all(bytes)
    }

    fn pad(&mut self, align: u64) -> io::Result<()> {
        let to = self.pos.next_multiple_of(align.max(1));
        let zero = [0u8; 16];

        while self.pos < to {
            let k = ((to - self.pos) as usize).min(zero.len());

            self.put(&zero[..k])?;
        }

        Ok(())
    }
}

fn io_err(path: &Path) -> impl Fn(io::Error) -> ObjectError + '_ {
    move |source| ObjectError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// The characteristics bits for an alignment, or `None` above 8192.
fn align_bits(align: u64) -> Option<u32> {
    let a = align.max(1).next_power_of_two();

    (a <= 8192).then(|| (a.trailing_zeros() + 1) << 20)
}

/// The string table: a 4-byte size, then names.
struct Strings {
    bytes: Vec<u8>,
}

impl Strings {
    fn new() -> Self {
        Self {
            bytes: vec![0; 4],
        }
    }

    fn add(&mut self, name: &str) -> u32 {
        let at = self.bytes.len() as u32;

        self.bytes.extend_from_slice(name.as_bytes());
        self.bytes.push(0);
        at
    }

    /// The 8-byte name field: the name itself when it fits, else the table offset.
    fn field(&mut self, name: &str) -> [u8; 8] {
        let mut f = [0u8; 8];

        if name.len() <= 8 {
            f[..name.len()].copy_from_slice(name.as_bytes());
        } else {
            let at = self.add(name);

            f[4..].copy_from_slice(&at.to_le_bytes());
        }

        f
    }
}

/// One symbol table entry.
struct Entry {
    name: [u8; 8],
    value: u32,
    section: i16,
    ty: u16,
    class: u8,
    aux: u8,
}

impl Entry {
    fn bytes(&self) -> [u8; 18] {
        let mut b = [0u8; 18];

        b[..8].copy_from_slice(&self.name);
        b[8..12].copy_from_slice(&self.value.to_le_bytes());
        b[12..14].copy_from_slice(&self.section.to_le_bytes());
        b[14..16].copy_from_slice(&self.ty.to_le_bytes());
        b[16] = self.class;
        b[17] = self.aux;
        b
    }
}

/// Where a section lands in the file.
#[derive(Clone, Copy, Default)]
struct Place {
    data: u64,
    relocs: u64,
}

/// The COFF writer.
pub(crate) struct CoffSink<'a> {
    spec: ObjectSpec,
    dir: PathBuf,
    tag: String,
    secs: Vec<Sec>,
    names: String,
    runs: Vec<Run<'a>>,
    next_sym: u32,
    defs: Vec<Def>,
    error: Option<ObjectError>,
}

impl<'a> CoffSink<'a> {
    /// A writer for `spec`, spooling under `scratch`.
    ///
    /// # Errors
    /// When the machine is not x86-64 or arm64, or the scratch directory cannot be made.
    pub(crate) fn new(spec: ObjectSpec, scratch: &Path) -> Result<Self, ObjectError> {
        if !matches!(spec.machine, Machine::X64 | Machine::A64) {
            return Err(ObjectError::Missing {
                what: format!("COFF objects for {:?} are not written", spec.machine),
            });
        }

        std::fs::create_dir_all(scratch).map_err(io_err(scratch))?;
        let tag = format!(
            "jaic-coff-{}-{}",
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
            error: None,
        })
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
        let at = s.len.next_multiple_of(align);
        let gap = at - s.len;

        s.align = s.align.max(align);
        s.len = at;

        if gap > 0 && !s.bss() {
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

    fn def(&self, id: u32) -> Option<Def> {
        self.defs
            .get(id as usize)
            .copied()
            .filter(|d| d.sec != NONE)
    }

    fn out_of_range(&self, sec: usize, off: u64) -> ObjectError {
        ObjectError::OutOfRange {
            section: self.secs[sec].name.clone(),
            offset: off,
        }
    }

    /// The definition of the target of `rec` when the record is resolved in place.
    fn in_place(&self, sec: usize, rec: Rec) -> Option<Def> {
        if !matches!(rec.field(), Field::PcRel32 | Field::Branch26) {
            return None;
        }

        let def = self.def(rec.sym_target()?)?;

        (def.sec as usize == sec
            && matches!(
                self.run_of(rec.target).binding,
                Binding::Local | Binding::Hidden
            ))
        .then_some(def)
    }

    /// Calls `f` on every relocation record of section `sec`.
    fn each_rec(
        &self,
        sec: usize,
        mut f: impl FnMut(Rec) -> Result<(), ObjectError>,
    ) -> Result<(), ObjectError> {
        let s = &self.secs[sec];
        let Some(mut r) = s.rel.reader().map_err(io_err(&s.rel.path))? else {
            return Ok(());
        };

        for _ in 0..s.rels {
            let mut b = [0u8; 24];

            r.read_exact(&mut b).map_err(io_err(&s.rel.path))?;
            f(Rec::from_bytes(&b))?;
        }

        Ok(())
    }

    /// What goes into the section for `rec`; `def` is the target when it is resolved in place.
    fn patch(&self, sec: usize, rec: Rec, def: Option<Def>) -> Result<Patch, ObjectError> {
        let bad = || self.out_of_range(sec, rec.off);
        let a = rec.addend;

        Ok(match rec.field() {
            Field::Word64 if a == 0 => Patch::Nothing,
            Field::Word64 => Patch::Set(8, a.to_le_bytes()),
            Field::Word32 => {
                if !(-(1i64 << 31)..1 << 32).contains(&a) {
                    return Err(bad());
                }

                word32(a as u32)
            }
            Field::PcRel32 => {
                let v = match def {
                    Some(d) => (d.off as i64).wrapping_add(a).wrapping_sub(rec.off as i64),
                    None => a + 4,
                };
                let v = i32::try_from(v).map_err(|_| bad())?;

                word32(v as u32)
            }
            Field::Section16 | Field::Instruction => {
                if a != 0 {
                    return Err(bad());
                }

                Patch::Nothing
            }
            Field::Branch26 => match def {
                None if a == 0 => Patch::Nothing,
                None => return Err(bad()),
                Some(d) => {
                    let v = (d.off as i64).wrapping_add(a).wrapping_sub(rec.off as i64);

                    if v % 4 != 0 || !(-(1 << 27)..1 << 27).contains(&v) {
                        return Err(bad());
                    }

                    Patch::Branch((v >> 2) as u32 & 0x03ff_ffff)
                }
            },
        })
    }

    /// Patches the fields, counts the records the file keeps and marks the symbols they name.
    fn resolve(&mut self, referenced: &mut [u64]) -> Result<(), ObjectError> {
        for sec in 0..self.secs.len() {
            if self.secs[sec].rels == 0 {
                continue;
            }

            let s = &self.secs[sec];
            let path = s.data.path.clone();
            let mut patcher = if s.data.created {
                Some(Patcher::open(&path, s.len).map_err(io_err(&path))?)
            } else {
                None
            };
            let mut kept = 0;

            self.each_rec(sec, |rec| {
                if self.secs[sec].bss() {
                    return Err(self.out_of_range(sec, rec.off));
                }

                let def = self.in_place(sec, rec);

                if def.is_none() {
                    kept += 1;

                    if let Some(t) = rec.sym_target() {
                        referenced[t as usize / 64] |= 1 << (t % 64);
                    }
                }

                let patch = self.patch(sec, rec, def)?;

                if matches!(patch, Patch::Nothing) {
                    return Ok(());
                }

                let n = match patch {
                    Patch::Set(n, _) => n,
                    _ => 4,
                };
                let at = patcher
                    .as_mut()
                    .ok_or_else(|| self.out_of_range(sec, rec.off))?;

                if rec.off + n as u64 > self.secs[sec].len {
                    return Err(self.out_of_range(sec, rec.off));
                }

                let field = at.bytes(rec.off, n).map_err(io_err(&path))?;

                match patch {
                    Patch::Set(_, v) => field.copy_from_slice(&v[..n]),
                    Patch::Branch(imm) => {
                        let old = u32::from_le_bytes([field[0], field[1], field[2], field[3]]);

                        field.copy_from_slice(&((old & 0xfc00_0000) | imm).to_le_bytes());
                    }
                    Patch::Nothing => {}
                }

                Ok(())
            })?;

            if let Some(mut p) = patcher {
                p.flush().map_err(io_err(&path))?;
            }

            self.secs[sec].kept = kept;
        }

        Ok(())
    }

    /// The symbols the table holds: defined locals, then every global that is defined or used.
    fn symbol_order(&self, referenced: &[u64]) -> Result<[Vec<u32>; 2], ObjectError> {
        let mut order: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
        let mut run = 0;

        for id in 0..self.next_sym {
            while run + 1 < self.runs.len() && self.runs[run + 1].base <= id {
                run += 1;
            }

            let defined = self.def(id).is_some();
            let used = referenced[id as usize / 64] >> (id % 64) & 1 == 1;

            match self.runs[run].binding {
                Binding::Local if defined => order[0].push(id),
                Binding::Local if used => return Err(ObjectError::Undefined(self.name_of(id))),
                Binding::Local => {}
                _ if defined || used => order[1].push(id),
                _ => {}
            }
        }

        Ok(order)
    }

    /// Where every section's bytes and relocations go, and where the symbol table starts.
    fn place(&self) -> (Vec<Place>, u64) {
        let mut pos = 20 + 40 * self.secs.len() as u64;
        let mut places = Vec::new();

        for s in &self.secs {
            let mut p = Place::default();

            if !s.bss() && s.len > 0 {
                pos = pos.next_multiple_of(4);
                p.data = pos;
                pos += s.len;
            }

            if s.kept > 0 {
                p.relocs = pos;
                pos += 10 * (s.kept + u64::from(s.kept > 0xffff));
            }

            places.push(p);
        }

        (places, pos)
    }

    fn characteristics(&self, s: &Sec) -> Result<u32, ObjectError> {
        let align = align_bits(s.align).ok_or_else(|| ObjectError::OutOfRange {
            section: s.name.clone(),
            offset: 0,
        })?;
        let overflow = if s.kept > 0xffff {
            NRELOC_OVFL
        } else {
            0
        };

        // Some sections hold no bytes of their own and take no alignment.
        Ok(s.flags
            | overflow
            | if s.flags & LNK_INFO != 0 {
                0x0010_0000
            } else {
                align
            })
    }

    fn write_headers(
        &self,
        wr: &mut Wr,
        strings: &mut Strings,
        places: &[Place],
        symtab: (u64, u32),
    ) -> Result<(), ObjectError> {
        let path = wr.path.clone();
        let werr = io_err(&path);
        let machine: u16 = if self.spec.machine == Machine::X64 {
            0x8664
        } else {
            0xaa64
        };
        let mut h = [0u8; 20];

        h[..2].copy_from_slice(&machine.to_le_bytes());
        h[2..4].copy_from_slice(&(self.secs.len() as u16).to_le_bytes());
        h[8..12].copy_from_slice(&(symtab.0 as u32).to_le_bytes());
        h[12..16].copy_from_slice(&symtab.1.to_le_bytes());
        wr.put(&h).map_err(&werr)?;

        for (s, p) in self.secs.iter().zip(places) {
            let name = if s.name.len() <= 8 {
                strings.field(&s.name)
            } else {
                let at = strings.add(&s.name);
                let mut f = [0u8; 8];
                let text = format!("/{at}");

                f[..text.len()].copy_from_slice(text.as_bytes());
                f
            };
            let mut b = [0u8; 40];

            b[..8].copy_from_slice(&name);
            b[16..20].copy_from_slice(&(s.len as u32).to_le_bytes());
            b[20..24].copy_from_slice(&(p.data as u32).to_le_bytes());
            b[24..28].copy_from_slice(&(p.relocs as u32).to_le_bytes());
            b[32..34].copy_from_slice(&(s.kept.min(0xffff) as u16).to_le_bytes());
            b[36..40].copy_from_slice(&self.characteristics(s)?.to_le_bytes());
            wr.put(&b).map_err(&werr)?;
        }

        Ok(())
    }

    /// Writes the bytes and the relocation table of every section, in order.
    fn copy_sections(
        &self,
        wr: &mut Wr,
        places: &[Place],
        index: &[u32],
    ) -> Result<(), ObjectError> {
        let path = wr.path.clone();
        let werr = io_err(&path);

        for (i, (s, p)) in self.secs.iter().zip(places).enumerate() {
            if p.data != 0 {
                wr.pad(4).map_err(&werr)?;
                debug_assert_eq!(wr.pos, p.data);

                if let Some(r) = s.data.reader().map_err(io_err(&s.data.path))? {
                    let n = io::copy(&mut r.take(s.len), &mut wr.w).map_err(&werr)?;

                    wr.pos += n;

                    if n != s.len {
                        return Err(self.out_of_range(i, n));
                    }
                } else {
                    return Err(self.out_of_range(i, 0));
                }
            }

            if p.relocs != 0 {
                self.write_relocs(wr, i, index)?;
            }
        }

        Ok(())
    }

    /// Writes the relocation table of section `sec`; resolved records are left out.
    fn write_relocs(&self, wr: &mut Wr, sec: usize, index: &[u32]) -> Result<(), ObjectError> {
        let path = wr.path.clone();
        let werr = io_err(&path);
        let kept = self.secs[sec].kept;

        if kept > 0xffff {
            let mut b = [0u8; 10];

            b[..4].copy_from_slice(&((kept + 1) as u32).to_le_bytes());
            wr.put(&b).map_err(&werr)?;
        }

        self.each_rec(sec, |rec| {
            if self.in_place(sec, rec).is_some() {
                return Ok(());
            }

            let symbol = match rec.sym_target() {
                Some(t) => index[t as usize],
                None => 2 * rec.target,
            };
            let off = u32::try_from(rec.off).map_err(|_| self.out_of_range(sec, rec.off))?;
            let mut b = [0u8; 10];

            b[..4].copy_from_slice(&off.to_le_bytes());
            b[4..8].copy_from_slice(&symbol.to_le_bytes());
            b[8..].copy_from_slice(&rec.ty.to_le_bytes());
            wr.put(&b).map_err(&werr)
        })
    }

    /// Writes one symbol table entry.
    fn entry(wr: &mut Wr, e: &Entry) -> Result<(), ObjectError> {
        let path = wr.path.clone();

        wr.put(&e.bytes()).map_err(io_err(&path))
    }

    /// The type field of a symbol.
    fn sym_type(&self, id: u32) -> u16 {
        if self.run_of(id).kind == SymKind::Func {
            TYPE_FUNCTION
        } else {
            0
        }
    }

    /// A symbol defined in a section: (section number, value).
    fn place_of(&self, id: u32) -> Result<(i16, u32), ObjectError> {
        match self.def(id) {
            Some(d) => Ok((
                (d.sec + 1) as i16,
                u32::try_from(d.off).map_err(|_| self.out_of_range(d.sec as usize, d.off))?,
            )),
            None => Ok((0, 0)),
        }
    }

    /// Writes the symbol table: section symbols, defined locals, then the globals.
    fn write_symtab(
        &self,
        wr: &mut Wr,
        strings: &mut Strings,
        order: &[Vec<u32>; 2],
        index: &[u32],
    ) -> Result<(), ObjectError> {
        for (i, s) in self.secs.iter().enumerate() {
            Self::entry(
                wr,
                &Entry {
                    name: strings.field(&s.name),
                    value: 0,
                    section: (i + 1) as i16,
                    ty: 0,
                    class: CLASS_STATIC,
                    aux: 1,
                },
            )?;
            let mut aux = [0u8; 18];

            aux[..4].copy_from_slice(&(s.len as u32).to_le_bytes());
            aux[4..6].copy_from_slice(&(s.kept.min(0xffff) as u16).to_le_bytes());
            let path = wr.path.clone();

            wr.put(&aux).map_err(io_err(&path))?;
        }

        // The default of a weak symbol is a global of its own, so two objects that define the same
        // weak symbol must not define the same default: it is named after the object's first
        // defined global symbol.
        let unique = order[1]
            .iter()
            .find(|&&id| self.def(id).is_some() && self.run_of(id).binding != Binding::Weak)
            .map_or(String::new(), |&id| format!(".{}", self.name_of(id)));
        let mut name = String::new();

        for &id in &order[0] {
            name.clear();
            self.name_into(id, &mut name);
            let (section, value) = self.place_of(id)?;

            Self::entry(
                wr,
                &Entry {
                    name: strings.field(&name),
                    value,
                    section,
                    ty: self.sym_type(id),
                    class: CLASS_STATIC,
                    aux: 0,
                },
            )?;
        }

        for &id in &order[1] {
            name.clear();
            self.name_into(id, &mut name);
            let (section, value) = self.place_of(id)?;
            let ty = self.sym_type(id);

            if self.run_of(id).binding != Binding::Weak {
                Self::entry(
                    wr,
                    &Entry {
                        name: strings.field(&name),
                        value,
                        section,
                        ty,
                        class: CLASS_EXTERNAL,
                        aux: 0,
                    },
                )?;
                continue;
            }

            Self::entry(
                wr,
                &Entry {
                    name: strings.field(&name),
                    value: 0,
                    section: 0,
                    ty,
                    class: CLASS_WEAK_EXTERNAL,
                    aux: 1,
                },
            )?;
            let mut aux = [0u8; 18];

            aux[..4].copy_from_slice(&(index[id as usize] + 2).to_le_bytes());
            aux[4..8].copy_from_slice(&SEARCH_ALIAS.to_le_bytes());
            let path = wr.path.clone();

            wr.put(&aux).map_err(io_err(&path))?;
            let default = format!(".weak.{name}.default{unique}");

            Self::entry(
                wr,
                &Entry {
                    name: strings.field(&default),
                    value,
                    section: if self.def(id).is_some() {
                        section
                    } else {
                        ABSOLUTE
                    },
                    ty,
                    class: CLASS_EXTERNAL,
                    aux: 0,
                },
            )?;
        }

        Ok(())
    }

    fn run_finish(&mut self, path: &Path) -> Result<(), ObjectError> {
        if let Some(e) = self.error.take() {
            return Err(e);
        }

        if self.secs.len() > MAX_SECTIONS {
            return Err(ObjectError::Missing {
                what: "a COFF object with more than 32,767 sections needs the big-object format, which is not written".into(),
            });
        }

        if let Some(i) = self.secs.iter().position(|s| s.len > u64::from(u32::MAX)) {
            return Err(self.out_of_range(i, self.secs[i].len));
        }

        for s in &mut self.secs {
            s.data.seal().map_err(io_err(&s.data.path))?;
            s.rel.seal().map_err(io_err(&s.rel.path))?;
        }

        let mut referenced = vec![0u64; (self.next_sym as usize).div_ceil(64)];

        self.resolve(&mut referenced)?;
        let order = self.symbol_order(&referenced)?;
        // Symbol slots: two for every section symbol, one for a local, one for a global (three
        // for a weak one: the symbol, its auxiliary record and its default).
        let mut index = vec![0u32; self.next_sym as usize];
        let mut slot = 2 * self.secs.len() as u32;

        for &id in &order[0] {
            index[id as usize] = slot;
            slot += 1;
        }

        for &id in &order[1] {
            index[id as usize] = slot;
            slot += if self.run_of(id).binding == Binding::Weak {
                3
            } else {
                1
            };
        }

        let (places, symtab_at) = self.place();

        if symtab_at > u64::from(u32::MAX) {
            return Err(self.out_of_range(0, symtab_at));
        }

        let mut wr = Wr {
            w: BufWriter::new(File::create(path).map_err(io_err(path))?),
            pos: 0,
            path: path.to_path_buf(),
        };
        let mut strings = Strings::new();

        self.write_headers(&mut wr, &mut strings, &places, (symtab_at, slot))?;
        self.copy_sections(&mut wr, &places, &index)?;
        self.write_symtab(&mut wr, &mut strings, &order, &index)?;
        debug_assert_eq!(wr.pos, symtab_at + 18 * u64::from(slot));

        let size = strings.bytes.len() as u32;

        strings.bytes[..4].copy_from_slice(&size.to_le_bytes());
        wr.put(&strings.bytes).map_err(io_err(path))?;
        wr.w.flush().map_err(io_err(path))
    }
}

/// The patch of a 32-bit field.
fn word32(v: u32) -> Patch {
    if v == 0 {
        Patch::Nothing
    } else {
        let b = v.to_le_bytes();

        Patch::Set(4, [b[0], b[1], b[2], b[3], 0, 0, 0, 0])
    }
}

impl<'a> ObjectSink<'a> for CoffSink<'a> {
    fn spec(&self) -> &ObjectSpec {
        &self.spec
    }

    fn section(&mut self, kind: SectionKind<'_>, align: u32) -> SectionId {
        let data = INITIALIZED | READ;
        let (name, flags) = match kind {
            SectionKind::Text => (".text".to_string(), CODE | EXECUTE | READ),
            SectionKind::ReadOnly | SectionKind::ReadOnlyRelocated => (".rdata".into(), data),
            SectionKind::Data => (".data".into(), data | WRITE),
            SectionKind::Bss => (".bss".into(), UNINITIALIZED | READ | WRITE),
            SectionKind::Dwarf(n) => (format!(".debug_{n}"), data | DISCARDABLE),
            SectionKind::CodeViewSymbols => (".debug$S".into(), data | DISCARDABLE),
            SectionKind::CodeViewTypes => (".debug$T".into(), data | DISCARDABLE),
            SectionKind::EhFrame => (".eh_frame".into(), data),
            SectionKind::Pdata => (".pdata".into(), data),
            SectionKind::Xdata => (".xdata".into(), data),
            SectionKind::CompactUnwind => ("__compact_unwind".into(), data),
            SectionKind::Directives => (".drectve".into(), LNK_INFO | LNK_REMOVE),
            SectionKind::Named {
                name,
                code,
                writable,
            } => (
                name.to_string(),
                if code {
                    CODE | EXECUTE | READ
                } else {
                    data
                } | if writable {
                    WRITE
                } else {
                    0
                },
            ),
        };

        if let Some(i) = self
            .secs
            .iter()
            .position(|s| s.name == name && s.flags == flags)
        {
            let s = &mut self.secs[i];

            s.align = s.align.max(u64::from(align));

            return SectionId(i as u32);
        }

        let n = self.secs.len();
        let spool = |what: &str| Spool::new(self.dir.join(format!("{}-{n}.{what}", self.tag)));

        self.secs.push(Sec {
            name,
            flags,
            align: u64::from(align.max(1)),
            len: 0,
            data: spool("bin"),
            rel: spool("rel"),
            rels: 0,
            kept: 0,
        });
        SectionId(n as u32)
    }

    fn append(&mut self, section: SectionId, bytes: &[u8], align: u32) -> u64 {
        let at = self.pad_to(section, align);

        self.secs[section.0 as usize].len += bytes.len() as u64;

        if !self.secs[section.0 as usize].bss() {
            self.spooled(section, |s| s.data.write(bytes));
        }

        at
    }

    fn section_len(&self, section: SectionId) -> Option<u64> {
        Some(self.secs[section.0 as usize].len)
    }

    fn append_zero(&mut self, section: SectionId, size: u64, align: u32) -> u64 {
        let at = self.pad_to(section, align);

        self.secs[section.0 as usize].len += size;

        if !self.secs[section.0 as usize].bss() {
            self.spooled(section, |s| s.data.zeros(size));
        }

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

    fn define(&mut self, sym: SymId, section: SectionId, offset: u64, _size: u64) {
        debug_assert!(self.run_of(sym.0).count > 0);
        let at = sym.0 as usize;

        if self.defs.len() <= at {
            self.defs.resize(
                at + 1,
                Def {
                    sec: NONE,
                    off: 0,
                },
            );
        }

        self.defs[at] = Def {
            sec: section.0,
            off: offset,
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
        let Some((ty, field)) = reloc_type(self.spec.machine, kind) else {
            self.fail(ObjectError::NoRelocation {
                kind,
                format: self.spec.format,
                machine: self.spec.machine,
            });

            return;
        };
        let (target, flags) = match target {
            RelocTarget::Sym(s) => (s.0, 0),
            RelocTarget::Section(s) => (s.0, SECTION_TARGET),
        };
        let rec = Rec {
            off: offset,
            addend,
            target,
            ty,
            field: FIELDS.iter().position(|f| *f == field).expect("listed") as u8,
            flags,
        };
        let s = &mut self.secs[section.0 as usize];
        let path = s.rel.path.clone();

        s.rels += 1;

        if let Err(source) = s.rel.write(&rec.bytes()) {
            self.fail(ObjectError::Io {
                path,
                source,
            });
        }
    }

    fn finish(mut self: Box<Self>, path: &Path) -> Result<(), ObjectError> {
        self.run_finish(path)
    }
}
