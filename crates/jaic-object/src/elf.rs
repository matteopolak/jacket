//! The ELF object writer (part O1): an `ObjectSink` for x86-64 and arm64 that spools section
//! bytes and relocations to files under the scratch directory and lays the file out in `finish`.
//!
//! The file is: header, section bytes, `.rela.*` sections, `.symtab` (null, section symbols,
//! locals, then globals), `.strtab`, `.shstrtab`, the section header table. Symbol names live in
//! one buffer; a `local_symbols` name is asked for only when its symbol is written.
//!
//! What is resolved here: a pc-relative reference (`Rel32`, `X64Pc32`, `X64Plt32`, `A64Call26`,
//! `A64Jump26`) from a section to a `Local` or `Hidden` symbol defined in the same section is
//! patched in place and writes no relocation record, unless `ObjectSpec::function_sections`.
//! A `Global` or `Weak` target stays a record, because a linker may interpose it.
//!
//! With `function_sections` every `Func` symbol defined over a range of the text section (size
//! above zero) becomes its own `.text.<name>` section; bytes between the ranges are dropped.
//! More than 0xfeff sections use the extended section numbering (`.symtab_shndx`).
//!
//! Written from the ELF specification, the System V x86-64 psABI and the ELF for the Arm 64-bit
//! Architecture document.
#![allow(
    clippy::disallowed_methods,
    reason = "an ELF object for x86-64 and arm64 is little-endian, so its fields are written as such"
)]

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    Binding, InPlace, Machine, ObjectError, ObjectSink, ObjectSpec, Piece, RelocKind, RelocTarget,
    SectionId, SectionKind, SymId, SymKind, SymbolNames,
};

mod piece;
mod reloc;

use reloc::{Patcher, pcrel_field, reloc_type};
pub(crate) use reloc::{in_place_field, patch_field};

const SHF_WRITE: u64 = 1;
const SHF_ALLOC: u64 = 2;
const SHF_EXEC: u64 = 4;
const SHF_MERGE: u64 = 0x10;
const SHF_STRINGS: u64 = 0x20;
const SHF_INFO_LINK: u64 = 0x40;
const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
const SHT_NOBITS: u32 = 8;
const SHT_SYMTAB_SHNDX: u32 = 18;
const SHT_X86_64_UNWIND: u32 = 0x7000_0001;
const SHN_LORESERVE: usize = 0xff00;
const SHN_XINDEX: u16 = 0xffff;
const SECTION_TARGET: u32 = 1 << 31;
const NONE: u32 = u32::MAX;
/// Relocation records read from a spool at a time.
const REC_RUN: u64 = 512;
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
    ty: u32,
    flags: u64,
    align: u64,
    len: u64,
    text: bool,
    data: Spool,
    rel: Spool,
    rels: u64,
}

#[derive(Clone, Copy)]
struct Def {
    sec: u32,
    off: u64,
    size: u64,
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

/// One relocation as spooled: 24 bytes. `ty` is the ELF relocation type, with the top bit set
/// when `target` is a section.
#[derive(Clone, Copy)]
struct Rec {
    off: u64,
    addend: i64,
    target: u32,
    ty: u32,
}

impl Rec {
    fn bytes(self) -> [u8; 24] {
        let mut b = [0; 24];

        b[..8].copy_from_slice(&self.off.to_le_bytes());
        b[8..16].copy_from_slice(&self.addend.to_le_bytes());
        b[16..20].copy_from_slice(&self.target.to_le_bytes());
        b[20..].copy_from_slice(&self.ty.to_le_bytes());
        b
    }

    fn from_bytes(b: &[u8; 24]) -> Self {
        let u8s = |at: usize| <[u8; 8]>::try_from(&b[at..at + 8]).expect("8 bytes");
        let u4s = |at: usize| <[u8; 4]>::try_from(&b[at..at + 4]).expect("4 bytes");

        Self {
            off: u64::from_le_bytes(u8s(0)),
            addend: i64::from_le_bytes(u8s(8)),
            target: u32::from_le_bytes(u4s(16)),
            ty: u32::from_le_bytes(u4s(20)),
        }
    }

    fn ty(self) -> u32 {
        self.ty & !SECTION_TARGET
    }

    fn sym_target(self) -> Option<u32> {
        (self.ty & SECTION_TARGET == 0).then_some(self.target)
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
        let zero = [0u8; 64];

        while self.pos < to {
            let k = ((to - self.pos) as usize).min(zero.len());

            self.put(&zero[..k])?;
        }

        Ok(())
    }
}

/// One section of the file.
struct Out {
    name: String,
    ty: u32,
    flags: u64,
    align: u64,
    size: u64,
    src: usize,
    start: u64,
    offset: u64,
}

/// The sections of the file, and how the sections made map to them.
struct Layout {
    outs: Vec<Out>,
    /// The first section of the file that came from section `i` made.
    first_out: Vec<usize>,
    /// With function sections: the text's functions, by start.
    parts: Vec<Part>,
    /// The text section that was split into `parts`.
    split: Option<usize>,
}

impl Layout {
    /// The section of the file and the offset in it of byte `off` of section `src` made.
    fn locate(&self, src: usize, off: u64) -> Option<(usize, u64)> {
        if self.split != Some(src) {
            return Some((self.first_out[src], off));
        }

        let i = self.parts.partition_point(|p| p.start <= off);

        (i > 0 && off <= self.parts[i - 1].end)
            .then(|| (self.parts[i - 1].out, off - self.parts[i - 1].start))
    }
}

/// A function's byte range in the text section and the section it becomes.
#[derive(Clone, Copy)]
struct Part {
    start: u64,
    end: u64,
    out: usize,
}

struct Sh {
    name: u32,
    ty: u32,
    flags: u64,
    offset: u64,
    size: u64,
    link: u32,
    info: u32,
    align: u64,
    entsize: u64,
}

fn io_err(path: &Path) -> impl Fn(io::Error) -> ObjectError + '_ {
    move |source| ObjectError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// The ELF writer.
pub(crate) struct ElfSink<'a> {
    spec: ObjectSpec,
    dir: PathBuf,
    tag: String,
    secs: Vec<Sec>,
    names: String,
    runs: Vec<Run<'a>>,
    next_sym: u32,
    defs: Vec<Def>,
    error: Option<ObjectError>,
    /// A bit per symbol: bound `Local` or `Hidden`, so references to it may be resolved here.
    /// Made at `finish`.
    early: Vec<u64>,
}

impl<'a> ElfSink<'a> {
    /// A writer for `spec`, spooling under `scratch`.
    ///
    /// # Errors
    /// When the machine is not x86-64 or arm64, or the scratch directory cannot be made.
    pub(crate) fn new(spec: ObjectSpec, scratch: &Path) -> Result<Self, ObjectError> {
        if !matches!(spec.machine, Machine::X64 | Machine::A64) {
            return Err(ObjectError::Missing {
                what: format!("ELF objects for {:?} are not written", spec.machine),
            });
        }

        std::fs::create_dir_all(scratch).map_err(io_err(scratch))?;
        let tag = format!(
            "jaic-elf-{}-{}",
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
            early: Vec::new(),
        })
    }

    /// A bit per symbol declared: whether it is bound `Local` or `Hidden`.
    fn early_bits(&self) -> Vec<u64> {
        let mut early = vec![0u64; (self.next_sym as usize).div_ceil(64)];

        for run in &self.runs {
            if matches!(run.binding, Binding::Local | Binding::Hidden) {
                for id in run.base..run.base + run.count {
                    early[id as usize / 64] |= 1 << (id % 64);
                }
            }
        }

        early
    }

    fn fail(&mut self, error: ObjectError) {
        if self.error.is_none() {
            self.error = Some(error);
        }
    }

    fn spooled(&mut self, section: SectionId, f: impl FnOnce(&mut Sec) -> io::Result<()>) {
        let s = &mut self.secs[section.0 as usize];

        if let Err(source) = f(s) {
            let path = s.data.path.clone();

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

        if gap > 0 && s.ty != SHT_NOBITS {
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

    fn resolves(&self, sec: usize, rec: Rec) -> bool {
        if self.spec.function_sections || pcrel_field(self.spec.machine, rec.ty()).is_none() {
            return false;
        }

        let Some(target) = rec.sym_target() else {
            return false;
        };

        self.early[target as usize / 64] >> (target % 64) & 1 == 1
            && self.def(target).is_some_and(|d| d.sec as usize == sec)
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

        // Read a run of records at a time.
        let mut buf = vec![0u8; 24 * REC_RUN.min(s.rels) as usize];
        let mut left = s.rels;

        while left > 0 {
            let n = REC_RUN.min(left) as usize;
            let run = &mut buf[..24 * n];

            r.read_exact(run).map_err(io_err(&s.rel.path))?;

            for b in run.as_chunks::<24>().0 {
                f(Rec::from_bytes(b))?;
            }

            left -= n as u64;
        }

        Ok(())
    }

    fn out_of_range(&self, sec: usize, off: u64) -> ObjectError {
        ObjectError::OutOfRange {
            section: self.secs[sec].name.clone(),
            offset: off,
        }
    }

    /// Patches resolved references and marks the symbols the remaining records name.
    fn resolve(&mut self, referenced: &mut [u64]) -> Result<(), ObjectError> {
        for sec in 0..self.secs.len() {
            if self.secs[sec].rels == 0 {
                continue;
            }

            let s = &self.secs[sec];
            let mut patcher = if s.data.created {
                Some(Patcher::open(&s.data.path, s.len).map_err(io_err(&s.data.path))?)
            } else {
                None
            };
            let machine = self.spec.machine;

            self.each_rec(sec, |rec| {
                if !self.resolves(sec, rec) {
                    if let Some(t) = rec.sym_target() {
                        referenced[t as usize / 64] |= 1 << (t % 64);
                    }

                    return Ok(());
                }

                let def = self.def(rec.target).expect("resolves checked it");
                let value = (def.off as i64)
                    .wrapping_add(rec.addend)
                    .wrapping_sub(rec.off as i64);
                let p = patcher
                    .as_mut()
                    .ok_or_else(|| self.out_of_range(sec, rec.off))?;
                let word = p.word(rec.off).map_err(io_err(&self.secs[sec].data.path))?;
                let field = pcrel_field(machine, rec.ty()).expect("resolves checked it");

                if !patch_field(field, word, value) {
                    return Err(self.out_of_range(sec, rec.off));
                }

                Ok(())
            })?;

            if let Some(mut p) = patcher {
                p.flush().map_err(io_err(&self.secs[sec].data.path))?;
            }
        }

        Ok(())
    }

    /// Which sections the file has: one per section made, or one per function for the text.
    fn plan(&self) -> Result<Layout, ObjectError> {
        let mut parts: Vec<Part> = Vec::new();
        let mut split = None;
        let text = self.secs.iter().position(|s| s.text);

        if let (true, Some(text)) = (self.spec.function_sections, text) {
            for (id, d) in self.defs.iter().enumerate() {
                if d.sec as usize == text
                    && d.size > 0
                    && self.run_of(id as u32).kind == SymKind::Func
                {
                    parts.push(Part {
                        start: d.off,
                        end: d.off + d.size,
                        out: id,
                    });
                }
            }

            parts.sort_by_key(|p| p.start);

            if let Some(w) = parts.windows(2).find(|w| w[0].end > w[1].start) {
                return Err(self.out_of_range(text, w[1].start));
            }

            if !parts.is_empty() {
                split = Some(text);
            }
        }

        let mut outs = Vec::new();
        let mut first_out = Vec::new();

        for (i, s) in self.secs.iter().enumerate() {
            first_out.push(outs.len());

            let push = |outs: &mut Vec<Out>, name: String, start: u64, size: u64| {
                outs.push(Out {
                    name,
                    ty: s.ty,
                    flags: s.flags,
                    align: s.align,
                    size,
                    src: i,
                    start,
                    offset: 0,
                });
            };

            if split == Some(i) {
                for p in &mut parts {
                    let mut name = String::from(".text.");

                    self.name_into(p.out as u32, &mut name);
                    p.out = outs.len();
                    push(&mut outs, name, p.start, p.end - p.start);
                }
            } else {
                push(&mut outs, s.name.clone(), 0, s.len);
            }
        }

        Ok(Layout {
            outs,
            first_out,
            parts,
            split,
        })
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

    /// Copies the bytes of every section into the file.
    fn copy_sections(&self, wr: &mut Wr, layout: &mut Layout) -> Result<(), ObjectError> {
        let path = wr.path.clone();

        for o in &mut layout.outs {
            wr.pad(o.align).map_err(io_err(&path))?;
            o.offset = wr.pos;

            let s = &self.secs[o.src];

            if o.ty == SHT_NOBITS {
                continue;
            }

            if let Some(mut r) = s.data.reader().map_err(io_err(&s.data.path))? {
                r.seek(SeekFrom::Start(o.start))
                    .map_err(io_err(&s.data.path))?;
                let n = io::copy(&mut r.take(o.size), &mut wr.w).map_err(io_err(&path))?;

                wr.pos += n;

                if n != o.size {
                    return Err(self.out_of_range(o.src, o.start + n));
                }
            }
        }

        Ok(())
    }

    /// Writes a `.rela` section for every section that keeps records: (section, offset, size).
    fn write_relas(
        &self,
        wr: &mut Wr,
        layout: &Layout,
        index: &[u32],
    ) -> Result<Vec<(usize, u64, u64)>, ObjectError> {
        let mut relas = Vec::new();
        let path = wr.path.clone();
        let werr = io_err(&path);

        for src in 0..self.secs.len() {
            if self.secs[src].rels == 0 {
                continue;
            }

            if layout.split != Some(src) {
                // One output section: its records go out as they are read.
                if let Some(rela) = self.stream_relas(wr, layout, index, src)? {
                    relas.push(rela);
                }

                continue;
            }

            let mut per: Vec<Vec<Rec>> = vec![Vec::new(); layout.outs.len()];
            let mut bad = None;

            self.each_rec(src, |rec| {
                if self.resolves(src, rec) {
                    return Ok(());
                }

                match layout.locate(src, rec.off) {
                    Some((out, off)) => per[out].push(Rec {
                        off,
                        ..rec
                    }),
                    None => {
                        bad.get_or_insert(rec.off);
                    }
                }

                Ok(())
            })?;

            if let Some(off) = bad {
                return Err(self.out_of_range(src, off));
            }

            for (out, recs) in per.iter().enumerate().filter(|(_, r)| !r.is_empty()) {
                wr.pad(8).map_err(&werr)?;
                let at = wr.pos;

                for rec in recs {
                    wr.put(&self.rela(layout, index, *rec)?).map_err(&werr)?;
                }

                relas.push((out, at, recs.len() as u64 * 24));
            }
        }

        Ok(relas)
    }

    /// Writes `.symtab` (and `.symtab_shndx` when needed) and returns the names for `.strtab`.
    fn write_symtab(
        &self,
        wr: &mut Wr,
        layout: &Layout,
        order: &[Vec<u32>; 2],
    ) -> Result<SymTab, ObjectError> {
        let path = wr.path.clone();
        let werr = io_err(&path);
        let wide = layout.outs.len() + 1 >= SHN_LORESERVE;
        let mut tab = SymTab {
            at: 0,
            size: 0,
            shndx_at: 0,
            shndx: Vec::new(),
            names: String::from("\0"),
        };

        wr.pad(8).map_err(&werr)?;
        tab.at = wr.pos;
        let mut entry = |wr: &mut Wr, e: Entry| -> Result<(), ObjectError> {
            let mut b = [0u8; 24];
            let big = e.sec >= SHN_LORESERVE;

            b[..4].copy_from_slice(&e.name.to_le_bytes());
            b[4] = e.info;
            b[5] = e.other;
            b[6..8].copy_from_slice(
                &(if big {
                    SHN_XINDEX
                } else {
                    e.sec as u16
                })
                .to_le_bytes(),
            );
            b[8..16].copy_from_slice(&e.value.to_le_bytes());
            b[16..].copy_from_slice(&e.size.to_le_bytes());

            if wide {
                tab.shndx.push(if big {
                    e.sec as u32
                } else {
                    0
                });
            }

            wr.put(&b).map_err(&werr)
        };
        // A symbol's run: the ids of each half of `order` ascend, so it is found by stepping on.
        let mut run = 0;
        let mut run_of = |id: u32| {
            if self.runs[run].base > id {
                run = 0;
            }

            while run + 1 < self.runs.len() && self.runs[run + 1].base <= id {
                run += 1;
            }

            &self.runs[run]
        };
        let section = |sec| Entry {
            sec,
            info: 3,
            ..Entry::default()
        };

        entry(wr, Entry::default())?;

        for i in 0..layout.outs.len() {
            entry(wr, section(1 + i))?;
        }

        for &id in order.iter().flatten() {
            let run = run_of(id);
            let at = tab.names.len() as u32;

            match &run.names {
                Names::One {
                    start,
                    len,
                } => tab
                    .names
                    .push_str(&self.names[*start as usize..(*start + *len) as usize]),
                Names::Run(f) => f(id - run.base, &mut tab.names),
            }

            tab.names.push('\0');
            let bind = match run.binding {
                Binding::Local => 0u8,
                Binding::Global | Binding::Hidden => 1,
                Binding::Weak => 2,
            };
            let mut e = Entry {
                name: at,
                other: if run.binding == Binding::Hidden {
                    2
                } else {
                    0
                },
                ..Entry::default()
            };

            if let Some(d) = self.def(id) {
                let (out, off) = layout
                    .locate(d.sec as usize, d.off)
                    .ok_or_else(|| self.out_of_range(d.sec as usize, d.off))?;

                e.sec = 1 + out;
                e.value = off;
                e.size = d.size;
                e.info = if run.kind == SymKind::Func {
                    2
                } else {
                    1
                };
            }

            e.info |= bind << 4;
            entry(wr, e)?;
        }

        tab.size = wr.pos - tab.at;

        if wide {
            wr.pad(4).map_err(&werr)?;
            tab.shndx_at = wr.pos;

            for v in &tab.shndx {
                wr.put(&v.to_le_bytes()).map_err(&werr)?;
            }
        }

        Ok(tab)
    }

    fn run_finish(&mut self, path: &Path) -> Result<(), ObjectError> {
        if let Some(e) = self.error.take() {
            return Err(e);
        }

        for s in &mut self.secs {
            s.data.seal().map_err(io_err(&s.data.path))?;
            s.rel.seal().map_err(io_err(&s.rel.path))?;
        }

        let mut referenced = vec![0u64; (self.next_sym as usize).div_ceil(64)];

        self.early = self.early_bits();
        self.resolve(&mut referenced)?;
        let mut layout = self.plan()?;
        let order = self.symbol_order(&referenced)?;
        // Symbol numbers: the null symbol, a section symbol per section, locals, globals.
        let mut index = vec![0u32; self.next_sym as usize];

        for (n, &id) in (1 + layout.outs.len() as u32..).zip(order.iter().flatten()) {
            index[id as usize] = n;
        }

        let first_global = 1 + (layout.outs.len() + order[0].len()) as u32;
        let mut wr = Wr {
            w: BufWriter::new(File::create(path).map_err(io_err(path))?),
            pos: 0,
            path: path.to_path_buf(),
        };

        wr.put(&[0; 64]).map_err(io_err(path))?;
        self.copy_sections(&mut wr, &mut layout)?;
        let relas = self.write_relas(&mut wr, &layout, &index)?;
        let symtab = self.write_symtab(&mut wr, &layout, &order)?;

        write_tables(&mut wr, &self.spec, &layout, &relas, &symtab, first_global)
            .map_err(io_err(path))
    }
}

/// What `write_symtab` made.
struct SymTab {
    at: u64,
    size: u64,
    shndx_at: u64,
    shndx: Vec<u32>,
    names: String,
}

/// One `.symtab` entry.
#[derive(Default)]
struct Entry {
    name: u32,
    info: u8,
    other: u8,
    sec: usize,
    value: u64,
    size: u64,
}

fn header(
    name: u32,
    ty: u32,
    flags: u64,
    place: (u64, u64),
    link_info: (u32, u32),
    align_entsize: (u64, u64),
) -> Sh {
    Sh {
        name,
        ty,
        flags,
        offset: place.0,
        size: place.1,
        link: link_info.0,
        info: link_info.1,
        align: align_entsize.0,
        entsize: align_entsize.1,
    }
}

/// Writes `.strtab`, `.shstrtab`, the section header table and the file header.
fn write_tables(
    wr: &mut Wr,
    spec: &ObjectSpec,
    layout: &Layout,
    relas: &[(usize, u64, u64)],
    symtab: &SymTab,
    first_global: u32,
) -> io::Result<()> {
    let wide = symtab.shndx_at != 0;
    let strtab_at = wr.pos;

    wr.put(symtab.names.as_bytes())?;

    let mut shstr = vec![0u8];
    let mut name_of = |n: &str| {
        let at = shstr.len() as u32;

        shstr.extend_from_slice(n.as_bytes());
        shstr.push(0);
        at
    };
    let mut heads = vec![header(0, 0, 0, (0, 0), (0, 0), (0, 0))];

    for o in &layout.outs {
        heads.push(header(
            name_of(&o.name),
            o.ty,
            o.flags,
            (o.offset, o.size),
            (0, 0),
            (o.align, u64::from(o.flags & SHF_STRINGS != 0)),
        ));
    }

    heads.push(header(
        name_of(".note.GNU-stack"),
        SHT_PROGBITS,
        0,
        (wr.pos, 0),
        (0, 0),
        (1, 0),
    ));
    let symtab_idx = (heads.len() + relas.len()) as u32;

    for &(out, at, size) in relas {
        heads.push(header(
            name_of(&format!(".rela{}", layout.outs[out].name)),
            SHT_RELA,
            SHF_INFO_LINK,
            (at, size),
            (symtab_idx, 1 + out as u32),
            (8, 24),
        ));
    }

    let strtab_idx = symtab_idx + 1 + u32::from(wide);

    heads.push(header(
        name_of(".symtab"),
        SHT_SYMTAB,
        0,
        (symtab.at, symtab.size),
        (strtab_idx, first_global),
        (8, 24),
    ));

    if wide {
        heads.push(header(
            name_of(".symtab_shndx"),
            SHT_SYMTAB_SHNDX,
            0,
            (symtab.shndx_at, symtab.shndx.len() as u64 * 4),
            (symtab_idx, 0),
            (4, 4),
        ));
    }

    heads.push(header(
        name_of(".strtab"),
        SHT_STRTAB,
        0,
        (strtab_at, symtab.names.len() as u64),
        (0, 0),
        (1, 0),
    ));
    let last_name = name_of(".shstrtab");
    let shstr_at = wr.pos;

    heads.push(header(
        last_name,
        SHT_STRTAB,
        0,
        (shstr_at, shstr.len() as u64),
        (0, 0),
        (1, 0),
    ));
    wr.put(&shstr)?;
    wr.pad(8)?;

    let shoff = wr.pos;
    let total = heads.len();

    if total >= SHN_LORESERVE {
        heads[0].size = total as u64;
        heads[0].link = (total - 1) as u32;
    }

    for h in &heads {
        let mut b = [0u8; 64];

        b[..4].copy_from_slice(&h.name.to_le_bytes());
        b[4..8].copy_from_slice(&h.ty.to_le_bytes());
        b[8..16].copy_from_slice(&h.flags.to_le_bytes());
        b[24..32].copy_from_slice(&h.offset.to_le_bytes());
        b[32..40].copy_from_slice(&h.size.to_le_bytes());
        b[40..44].copy_from_slice(&h.link.to_le_bytes());
        b[44..48].copy_from_slice(&h.info.to_le_bytes());
        b[48..56].copy_from_slice(&h.align.to_le_bytes());
        b[56..64].copy_from_slice(&h.entsize.to_le_bytes());
        wr.put(&b)?;
    }

    // The file header, now that the table's place is known.
    let mut h = [0u8; 64];
    let machine: u16 = if spec.machine == Machine::X64 {
        62
    } else {
        183
    };
    let (shnum, strndx) = if total >= SHN_LORESERVE {
        (0, SHN_XINDEX)
    } else {
        (total as u16, (total - 1) as u16)
    };

    h[..4].copy_from_slice(b"\x7fELF");
    h[4] = 2;
    h[5] = 1;
    h[6] = 1;
    h[16..18].copy_from_slice(&1u16.to_le_bytes());
    h[18..20].copy_from_slice(&machine.to_le_bytes());
    h[20..24].copy_from_slice(&1u32.to_le_bytes());
    h[40..48].copy_from_slice(&shoff.to_le_bytes());
    h[52..54].copy_from_slice(&64u16.to_le_bytes());
    h[58..60].copy_from_slice(&64u16.to_le_bytes());
    h[60..62].copy_from_slice(&shnum.to_le_bytes());
    h[62..64].copy_from_slice(&strndx.to_le_bytes());
    wr.w.seek(SeekFrom::Start(0))?;
    wr.w.write_all(&h)?;
    wr.w.flush()
}


impl<'a> ObjectSink<'a> for ElfSink<'a> {
    fn spec(&self) -> &ObjectSpec {
        &self.spec
    }

    fn section(&mut self, kind: SectionKind<'_>, align: u32) -> SectionId {
        let x64 = self.spec.machine == Machine::X64;
        let (name, ty, flags) = match kind {
            SectionKind::Text => (".text".to_string(), SHT_PROGBITS, SHF_ALLOC | SHF_EXEC),
            SectionKind::ReadOnly => (".rodata".into(), SHT_PROGBITS, SHF_ALLOC),
            SectionKind::ReadOnlyRelocated => {
                (".data.rel.ro".into(), SHT_PROGBITS, SHF_ALLOC | SHF_WRITE)
            }
            SectionKind::Data => (".data".into(), SHT_PROGBITS, SHF_ALLOC | SHF_WRITE),
            SectionKind::Bss => (".bss".into(), SHT_NOBITS, SHF_ALLOC | SHF_WRITE),
            // Its entries are NUL-terminated strings, so the linker may merge equal ones.
            SectionKind::Dwarf("str") => {
                (".debug_str".into(), SHT_PROGBITS, SHF_MERGE | SHF_STRINGS)
            }
            SectionKind::Dwarf(n) => (format!(".debug_{n}"), SHT_PROGBITS, 0),
            SectionKind::EhFrame => (
                ".eh_frame".into(),
                if x64 {
                    SHT_X86_64_UNWIND
                } else {
                    SHT_PROGBITS
                },
                SHF_ALLOC,
            ),
            SectionKind::Named {
                name,
                code,
                writable,
            } => (
                name.to_string(),
                SHT_PROGBITS,
                SHF_ALLOC
                    | if code {
                        SHF_EXEC
                    } else {
                        0
                    }
                    | if writable {
                        SHF_WRITE
                    } else {
                        0
                    },
            ),
            SectionKind::CodeViewSymbols => (".debug$S".into(), SHT_PROGBITS, SHF_ALLOC),
            SectionKind::CodeViewTypes => (".debug$T".into(), SHT_PROGBITS, SHF_ALLOC),
            SectionKind::Pdata => (".pdata".into(), SHT_PROGBITS, SHF_ALLOC),
            SectionKind::Xdata => (".xdata".into(), SHT_PROGBITS, SHF_ALLOC),
            SectionKind::CompactUnwind => ("__compact_unwind".into(), SHT_PROGBITS, SHF_ALLOC),
            SectionKind::Directives => (".drectve".into(), SHT_PROGBITS, SHF_ALLOC),
        };

        if let Some(i) = self
            .secs
            .iter()
            .position(|s| s.name == name && s.ty == ty && s.flags == flags)
        {
            let s = &mut self.secs[i];

            s.align = s.align.max(u64::from(align));

            return SectionId(i as u32);
        }

        let n = self.secs.len();
        let spool = |what: &str| Spool::new(self.dir.join(format!("{}-{n}.{what}", self.tag)));

        self.secs.push(Sec {
            text: kind == SectionKind::Text,
            name,
            ty,
            flags,
            align: u64::from(align.max(1)),
            len: 0,
            data: spool("bin"),
            rel: spool("rel"),
            rels: 0,
        });
        SectionId(n as u32)
    }

    fn append(&mut self, section: SectionId, bytes: &[u8], align: u32) -> u64 {
        let at = self.pad_to(section, align);

        self.secs[section.0 as usize].len += bytes.len() as u64;

        if self.secs[section.0 as usize].ty != SHT_NOBITS {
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

        if self.secs[section.0 as usize].ty != SHT_NOBITS {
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

    fn define(&mut self, sym: SymId, section: SectionId, offset: u64, size: u64) {
        debug_assert!(self.run_of(sym.0).count > 0);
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
        let Some(ty) = reloc_type(self.spec.machine, kind) else {
            self.fail(ObjectError::NoRelocation {
                kind,
                format: self.spec.format,
                machine: self.spec.machine,
            });

            return;
        };
        let (target, ty) = match target {
            RelocTarget::Sym(s) => (s.0, ty),
            RelocTarget::Section(s) => (s.0, ty | SECTION_TARGET),
        };
        let rec = Rec {
            off: offset,
            addend,
            target,
            ty,
        };
        let s = &mut self.secs[section.0 as usize];

        s.rels += 1;

        if let Err(source) = s.rel.write(&rec.bytes()) {
            let path = s.rel.path.clone();

            self.fail(ObjectError::Io {
                path,
                source,
            });
        }
    }

    fn defined_at(&self, sym: SymId) -> Option<(SectionId, u64)> {
        let d = self.defs.get(sym.0 as usize)?;

        (d.sec != NONE).then_some((SectionId(d.sec), d.off))
    }

    fn append_piece(&mut self, section: SectionId, piece: Piece, align: u32) -> u64 {
        self.add_piece(section, piece, align)
    }

    fn in_place(&self) -> Option<InPlace> {
        if self.spec.function_sections {
            return None;
        }

        Some(InPlace::new(self.spec.machine, self.early_bits()))
    }

    fn finish(mut self: Box<Self>, path: &Path) -> Result<(), ObjectError> {
        self.run_finish(path)
    }
}
