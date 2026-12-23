//! The Mach-O object writer (part O2): an `ObjectSink` for x86-64 and arm64 macOS (`MH_OBJECT`)
//! that spools section bytes and relocations to files under the scratch directory and lays the
//! file out in `finish`.
//!
//! The file is: header, load commands (one unnamed segment holding every section, the build
//! version when `ObjectSpec::macos_min` is set, `LC_SYMTAB`, `LC_DYSYMTAB`), section bytes,
//! relocation entries, the symbol table (locals, external definitions, undefined symbols) and the
//! string table. Section addresses are laid out from the sizes in `finish`, zero-fill sections
//! last. Symbol names live in one buffer, get the leading underscore when written, and a
//! `local_symbols` name is asked for only when its symbol is written.
//!
//! Relocations carry implicit addends: the writer stores them in the field. x86-64 pc-relative
//! fields hold `A + 4`, as the `X86_64_RELOC_*` types are relative to the end of the field; an
//! arm64 branch, page or page-offset field with an addend gets an `ARM64_RELOC_ADDEND` entry before
//! its own.
//!
//! The object has no `MH_SUBSECTIONS_VIA_SYMBOLS`, so a section is one atom to the linker. A
//! pc-relative branch or reference from a section to a defined, non-weak symbol of the same
//! section is patched in place and writes no entry.
//!
//! Sections with the debug attribute (`__DWARF` and `__LD,__compact_unwind`) keep addresses as
//! values in place, relative to the addresses this layout gives, and their references to symbols
//! defined here are section-relative entries: what lldb and `dsymutil` read.
//!
//! Written from the Mach-O file format reference (`<mach-o/loader.h>`, `nlist.h`, `reloc.h`,
//! `x86_64/reloc.h`, `arm64/reloc.h`).
#![allow(
    clippy::disallowed_methods,
    reason = "a Mach-O object for x86-64 and arm64 is little-endian, so its fields are written as such"
)]

use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

mod fix;
mod spool;

use fix::{By, Disp, Fix, Rec, SECTION_TARGET, fix_for};
use spool::{Patcher, Spool, Wr, io_err};

use crate::{
    Binding, Machine, ObjectError, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionId,
    SectionKind, SymId, SymKind, SymbolNames,
};

const MH_MAGIC_64: u32 = 0xfeed_facf;
const MH_OBJECT: u32 = 1;
const CPU_ARCH_ABI64: u32 = 0x0100_0000;
const CPU_TYPE_X86: u32 = 7;
const CPU_TYPE_ARM: u32 = 12;
const CPU_SUBTYPE_X86_64_ALL: u32 = 3;
const LC_SEGMENT_64: u32 = 0x19;
const LC_SYMTAB: u32 = 0x2;
const LC_DYSYMTAB: u32 = 0xb;
const LC_BUILD_VERSION: u32 = 0x32;
const PLATFORM_MACOS: u32 = 1;
const S_ZEROFILL: u32 = 1;
const S_COALESCED: u32 = 0xb;
const S_ATTR_PURE_INSTRUCTIONS: u32 = 0x8000_0000;
const S_ATTR_SOME_INSTRUCTIONS: u32 = 0x0000_0400;
const S_ATTR_DEBUG: u32 = 0x0200_0000;
const S_ATTR_NO_TOC: u32 = 0x4000_0000;
const S_ATTR_STRIP_STATIC_SYMS: u32 = 0x2000_0000;
const S_ATTR_LIVE_SUPPORT: u32 = 0x0800_0000;
const CODE_FLAGS: u32 = S_ATTR_PURE_INSTRUCTIONS | S_ATTR_SOME_INSTRUCTIONS;
const N_EXT: u8 = 1;
const N_PEXT: u8 = 0x10;
const N_SECT: u8 = 0xe;
const N_WEAK_REF: u16 = 0x40;
const N_WEAK_DEF: u16 = 0x80;
const ARM64_RELOC_ADDEND: u32 = 10;
/// The highest alignment a section can have: 2^15.
const MAX_ALIGN: u64 = 1 << 15;
const NONE: u32 = u32::MAX;

static NEXT_TAG: AtomicU64 = AtomicU64::new(0);

/// A section as the sink calls made it.
struct Sec {
    seg: String,
    name: String,
    flags: u32,
    align: u64,
    len: u64,
    data: Spool,
    rel: Spool,
    rels: u64,
}

impl Sec {
    fn zerofill(&self) -> bool {
        self.flags & 0xff == S_ZEROFILL
    }

    /// Whether addresses in this section are values in place (the debug attribute).
    fn addresses_in_place(&self) -> bool {
        self.flags & S_ATTR_DEBUG != 0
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
    binding: Binding,
    names: Names<'a>,
}

/// Where the sections are: written in `order` (zero-fill last), at `addr`, as section `ord`
/// (1-based) of the segment.
struct Layout {
    order: Vec<usize>,
    ord: Vec<u32>,
    addr: Vec<u64>,
    /// The file offset of address zero.
    base: u64,
    /// The end of the sections that have bytes in the file, as an address.
    data_end: u64,
    /// The end of every section.
    vm_end: u64,
    commands: u32,
    commands_size: u32,
}

/// The symbols of the table, in file order.
struct Groups {
    locals: Vec<u32>,
    defined: Vec<u32>,
    undefined: Vec<u32>,
}

/// What the symbol table pass wrote.
struct SymTab {
    at: u64,
    count: u32,
    strings: Vec<u8>,
}

/// The Mach-O writer.
pub(crate) struct MachoSink<'a> {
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

impl<'a> MachoSink<'a> {
    /// A writer for `spec`, spooling under `scratch`.
    ///
    /// # Errors
    /// When the machine is not x86-64 or arm64, or the scratch directory cannot be made.
    pub(crate) fn new(spec: ObjectSpec, scratch: &Path) -> Result<Self, ObjectError> {
        if !matches!(spec.machine, Machine::X64 | Machine::A64) {
            return Err(ObjectError::Missing {
                what: format!("Mach-O objects for {:?} are not written", spec.machine),
            });
        }

        std::fs::create_dir_all(scratch).map_err(io_err(scratch))?;
        let tag = format!(
            "jaic-macho-{}-{}",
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
        let align = u64::from(align.max(1)).next_power_of_two();
        let at = s.len.next_multiple_of(align);
        let gap = at - s.len;

        s.align = s.align.max(align);
        s.len = at;

        if align > MAX_ALIGN {
            let what = format!(
                "the Mach-O section `{},{}` is aligned to {align} bytes, the most is {MAX_ALIGN}",
                s.seg, s.name
            );

            self.fail(ObjectError::Missing {
                what,
            });
        } else if gap > 0 && !self.secs[section.0 as usize].zerofill() {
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

    /// An offset or count of the file that does not fit the format's 32 bits.
    fn too_big(&self, what: &str) -> ObjectError {
        ObjectError::Missing {
            what: format!("the Mach-O object is too large: {what} does not fit in 32 bits"),
        }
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

    /// Where the sections go and how many load commands there are.
    fn layout(&self) -> Result<Layout, ObjectError> {
        let n = self.secs.len();
        let order: Vec<usize> = (0..n)
            .filter(|&i| !self.secs[i].zerofill())
            .chain((0..n).filter(|&i| self.secs[i].zerofill()))
            .collect();
        let mut ord = vec![0; n];
        let mut addr = vec![0; n];
        let (mut cur, mut data_end) = (0u64, 0u64);

        for (k, &i) in order.iter().enumerate() {
            let s = &self.secs[i];

            ord[i] = k as u32 + 1;
            addr[i] = cur.next_multiple_of(s.align);
            cur = addr[i] + s.len;

            if !s.zerofill() {
                data_end = cur;
            }
        }

        let build = self.spec.macos_min.is_some();
        let sizes = [72 + 80 * n as u32, 24 * u32::from(build), 24, 80];
        let commands_size: u32 = sizes.iter().sum();
        let commands = 3 + u32::from(build);
        let base = (32 + u64::from(commands_size)).next_multiple_of(16);

        if base + cur > u64::from(u32::MAX) {
            return Err(self.too_big("the section data"));
        }

        Ok(Layout {
            order,
            ord,
            addr,
            base,
            data_end,
            vm_end: cur,
            commands,
            commands_size,
        })
    }

    /// What the writer does with `rec`, a relocation in section `sec`.
    fn dispose(&self, lay: &Layout, sec: usize, rec: Rec) -> Result<Disp, ObjectError> {
        let fix = rec.fix();
        let oor = || self.out_of_range(sec, rec.off);
        let a = rec.addend;
        let here = (lay.addr[sec] + rec.off) as i64;

        if self.secs[sec].zerofill() || rec.off + fix.width() > self.secs[sec].len {
            return Err(oor());
        }

        if rec.is_section() {
            let s = (lay.addr[rec.target as usize] as i64).wrapping_add(a);

            return Ok(Disp::Entry {
                by: By::Section(rec.target),
                content: if fix.x64_pcrel() {
                    s - here
                } else {
                    s
                },
                addend: 0,
            });
        }

        let def = self.def(rec.target);
        let same = def.is_some_and(|d| d.sec as usize == sec)
            && self.run_of(rec.target).binding != Binding::Weak;

        if let (true, Some(d), true) = (
            same,
            def,
            matches!(
                fix,
                Fix::X64Signed
                    | Fix::X64Signed1
                    | Fix::X64Signed2
                    | Fix::X64Signed4
                    | Fix::X64Branch
                    | Fix::A64Branch
            ),
        ) {
            return Ok(Disp::Resolved {
                value: (d.off as i64).wrapping_add(a).wrapping_sub(rec.off as i64),
            });
        }

        if let (Some(d), true, true) = (
            def,
            self.secs[sec].addresses_in_place(),
            matches!(
                fix,
                Fix::Abs64 | Fix::Abs32 | Fix::X64Signed | Fix::X64Branch
            ),
        ) {
            let s = ((lay.addr[d.sec as usize] + d.off) as i64).wrapping_add(a);

            return Ok(Disp::Entry {
                by: By::Section(d.sec),
                content: if fix.x64_pcrel() {
                    s - here
                } else {
                    s
                },
                addend: 0,
            });
        }

        if fix.a64_instruction() && !(-(1 << 23)..1 << 23).contains(&a) {
            return Err(oor());
        }

        Ok(Disp::Entry {
            by: By::Sym(rec.target),
            content: match fix {
                Fix::Abs64 | Fix::Abs32 => a,
                f if f.x64_pcrel() => a.wrapping_add(4),
                _ => 0,
            },
            addend: if fix.a64_instruction() {
                a
            } else {
                0
            },
        })
    }

    /// Stores what `disp` puts in the field of `rec`.
    fn store(
        &self,
        patcher: &mut Patcher,
        sec: usize,
        rec: Rec,
        disp: &Disp,
    ) -> Result<(), ObjectError> {
        let fix = rec.fix();
        let oor = || self.out_of_range(sec, rec.off);
        let path = &self.secs[sec].data.path;
        let werr = io_err(path);

        match *disp {
            Disp::Resolved {
                value,
            } if fix == Fix::A64Branch => {
                if value % 4 != 0 || !(-(1 << 27)..1 << 27).contains(&value) {
                    return Err(oor());
                }

                let word = patcher.field(rec.off, 4).map_err(&werr)?;
                let old = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
                let new = (old & 0xfc00_0000) | ((value >> 2) as u32 & 0x03ff_ffff);

                word.copy_from_slice(&new.to_le_bytes());
            }
            Disp::Resolved {
                value,
            } => {
                let v = i32::try_from(value).map_err(|_| oor())?;

                patcher
                    .field(rec.off, 4)
                    .map_err(&werr)?
                    .copy_from_slice(&v.to_le_bytes());
            }
            Disp::Entry {
                content: 0, ..
            } => {}
            Disp::Entry {
                content, ..
            } => match fix {
                Fix::Abs64 => patcher
                    .field(rec.off, 8)
                    .map_err(&werr)?
                    .copy_from_slice(&content.to_le_bytes()),
                Fix::Abs32 => {
                    if !(i64::from(i32::MIN)..=i64::from(u32::MAX)).contains(&content) {
                        return Err(oor());
                    }

                    patcher
                        .field(rec.off, 4)
                        .map_err(&werr)?
                        .copy_from_slice(&(content as u32).to_le_bytes());
                }
                f if f.x64_pcrel() => {
                    let v = i32::try_from(content).map_err(|_| oor())?;

                    patcher
                        .field(rec.off, 4)
                        .map_err(&werr)?
                        .copy_from_slice(&v.to_le_bytes());
                }
                _ => {}
            },
        }

        Ok(())
    }

    /// Patches every field and marks the symbols the entries name.
    fn fix_fields(&self, lay: &Layout, referenced: &mut [u64]) -> Result<(), ObjectError> {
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

            self.each_rec(sec, |rec| {
                let disp = self.dispose(lay, sec, rec)?;

                if let Disp::Entry {
                    by: By::Sym(t), ..
                } = disp
                {
                    referenced[t as usize / 64] |= 1 << (t % 64);
                }

                let p = patcher
                    .as_mut()
                    .ok_or_else(|| self.out_of_range(sec, rec.off))?;

                self.store(p, sec, rec, &disp)
            })?;

            if let Some(mut p) = patcher {
                p.flush().map_err(io_err(&self.secs[sec].data.path))?;
            }
        }

        Ok(())
    }

    /// The symbols the table holds: defined locals, then external definitions, then every
    /// undefined symbol that an entry names.
    fn groups(&self, referenced: &[u64]) -> Result<Groups, ObjectError> {
        let mut g = Groups {
            locals: Vec::new(),
            defined: Vec::new(),
            undefined: Vec::new(),
        };
        let mut run = 0;

        for id in 0..self.next_sym {
            while run + 1 < self.runs.len() && self.runs[run + 1].base <= id {
                run += 1;
            }

            let defined = self.def(id).is_some();
            let used = referenced[id as usize / 64] >> (id % 64) & 1 == 1;

            match self.runs[run].binding {
                Binding::Local if defined => g.locals.push(id),
                Binding::Local if used => return Err(ObjectError::Undefined(self.name_of(id))),
                Binding::Local => {}
                _ if defined => g.defined.push(id),
                _ if used => g.undefined.push(id),
                _ => {}
            }
        }

        Ok(g)
    }

    /// Copies the bytes of every section into the file at `base + address`.
    fn copy_sections(&self, wr: &mut Wr, lay: &Layout) -> Result<(), ObjectError> {
        let path = wr.path.clone();

        for &i in &lay.order {
            let s = &self.secs[i];

            if s.zerofill() {
                continue;
            }

            wr.pad_to(lay.base + lay.addr[i]).map_err(io_err(&path))?;

            if let Some(r) = s.data.reader().map_err(io_err(&s.data.path))? {
                let n = io::copy(&mut r.take(s.len), &mut wr.w).map_err(io_err(&path))?;

                wr.pos += n;

                if n != s.len {
                    return Err(self.out_of_range(i, n));
                }
            }
        }

        wr.pad_to(lay.base + lay.data_end).map_err(io_err(&path))
    }

    /// Writes the relocation entries of every section: (file offset, count) by section.
    fn write_entries(
        &self,
        wr: &mut Wr,
        lay: &Layout,
        index: &[u32],
    ) -> Result<Vec<(u32, u32)>, ObjectError> {
        let path = wr.path.clone();
        let werr = io_err(&path);
        let mut places = vec![(0, 0); self.secs.len()];

        wr.pad(8).map_err(&werr)?;

        for &sec in &lay.order {
            if self.secs[sec].rels == 0 {
                continue;
            }

            let at = wr.pos;
            let mut count = 0u64;
            let mut put = |wr: &mut Wr, off: u64, symbol: u32, bits: (u32, bool, u32, bool)| {
                let (ty, pcrel, len, ext) = bits;
                let word =
                    symbol | u32::from(pcrel) << 24 | len << 25 | u32::from(ext) << 27 | ty << 28;
                let mut b = [0u8; 8];

                b[..4].copy_from_slice(&(off as u32).to_le_bytes());
                b[4..].copy_from_slice(&word.to_le_bytes());
                count += 1;
                wr.put(&b).map_err(&werr)
            };

            self.each_rec(sec, |rec| {
                let disp = self.dispose(lay, sec, rec)?;
                let Disp::Entry {
                    by,
                    addend,
                    ..
                } = disp
                else {
                    return Ok(());
                };
                let (ty, pcrel, len) = rec.fix().info();
                let (symbol, ext) = match by {
                    By::Sym(t) => (index[t as usize], true),
                    By::Section(t) => (lay.ord[t as usize], false),
                };

                if symbol >= 1 << 24 || rec.off > i32::MAX as u64 {
                    return Err(self.out_of_range(sec, rec.off));
                }

                if addend != 0 {
                    let bits = (ARM64_RELOC_ADDEND, false, 2, false);

                    put(wr, rec.off, (addend & 0xff_ffff) as u32, bits)?;
                }

                put(wr, rec.off, symbol, (ty, pcrel, len, ext))
            })?;

            places[sec] = (
                u32::try_from(at).map_err(|_| self.too_big("a relocation table's offset"))?,
                u32::try_from(count).map_err(|_| self.too_big("a relocation count"))?,
            );
        }

        Ok(places)
    }

    /// Writes the symbol table and returns the strings for the string table.
    fn write_symtab(
        &self,
        wr: &mut Wr,
        lay: &Layout,
        groups: &Groups,
    ) -> Result<SymTab, ObjectError> {
        let path = wr.path.clone();
        let werr = io_err(&path);
        let mut tab = SymTab {
            at: 0,
            count: 0,
            strings: vec![0],
        };
        let mut name = String::new();

        wr.pad(8).map_err(&werr)?;
        tab.at = wr.pos;

        for (group, ids) in [&groups.locals, &groups.defined, &groups.undefined]
            .into_iter()
            .enumerate()
        {
            for &id in ids {
                name.clear();
                self.name_into(id, &mut name);
                let strx = tab.strings.len() as u32;

                tab.strings.push(b'_');
                tab.strings.extend_from_slice(name.as_bytes());
                tab.strings.push(0);

                let binding = self.run_of(id).binding;
                let (ty, sect, desc, value) = match (group, self.def(id)) {
                    (_, Some(d)) => {
                        let ty = N_SECT
                            | match binding {
                                Binding::Local => 0,
                                Binding::Hidden => N_EXT | N_PEXT,
                                _ => N_EXT,
                            };
                        let desc = if binding == Binding::Weak {
                            N_WEAK_DEF
                        } else {
                            0
                        };

                        (
                            ty,
                            lay.ord[d.sec as usize] as u8,
                            desc,
                            lay.addr[d.sec as usize] + d.off,
                        )
                    }
                    _ => (
                        N_EXT,
                        0,
                        if binding == Binding::Weak {
                            N_WEAK_REF
                        } else {
                            0
                        },
                        0,
                    ),
                };

                if lay.ord.len() > 255 {
                    return Err(self.too_big("the section number of a symbol"));
                }

                let mut b = [0u8; 16];

                b[..4].copy_from_slice(&strx.to_le_bytes());
                b[4] = ty;
                b[5] = sect;
                b[6..8].copy_from_slice(&desc.to_le_bytes());
                b[8..].copy_from_slice(&value.to_le_bytes());
                wr.put(&b).map_err(&werr)?;
                tab.count += 1;
            }
        }

        while !tab.strings.len().is_multiple_of(8) {
            tab.strings.push(0);
        }

        Ok(tab)
    }

    /// The file header and load commands.
    fn header(
        &self,
        lay: &Layout,
        places: &[(u32, u32)],
        groups: &Groups,
        tab: &SymTab,
    ) -> Result<Vec<u8>, ObjectError> {
        let mut h: Vec<u8> = Vec::new();
        let u32s = |h: &mut Vec<u8>, v: &[u32]| {
            for x in v {
                h.extend_from_slice(&x.to_le_bytes());
            }
        };
        let u64s = |h: &mut Vec<u8>, v: &[u64]| {
            for x in v {
                h.extend_from_slice(&x.to_le_bytes());
            }
        };
        let name16 = |h: &mut Vec<u8>, s: &str| {
            let mut b = [0u8; 16];

            b[..s.len()].copy_from_slice(s.as_bytes());
            h.extend_from_slice(&b);
        };
        let (cpu, sub) = match self.spec.machine {
            Machine::X64 => (CPU_ARCH_ABI64 | CPU_TYPE_X86, CPU_SUBTYPE_X86_64_ALL),
            _ => (CPU_ARCH_ABI64 | CPU_TYPE_ARM, 0),
        };

        u32s(
            &mut h,
            &[
                MH_MAGIC_64,
                cpu,
                sub,
                MH_OBJECT,
                lay.commands,
                lay.commands_size,
                0,
                0,
            ],
        );

        let n = self.secs.len() as u32;

        u32s(&mut h, &[LC_SEGMENT_64, 72 + 80 * n]);
        name16(&mut h, "");
        u64s(&mut h, &[0, lay.vm_end, lay.base, lay.data_end]);
        u32s(&mut h, &[7, 7, n, 0]);

        for &i in &lay.order {
            let s = &self.secs[i];
            let (reloff, nreloc) = places[i];

            name16(&mut h, &s.name);
            name16(&mut h, &s.seg);
            u64s(&mut h, &[lay.addr[i], s.len]);
            u32s(
                &mut h,
                &[
                    if s.zerofill() {
                        0
                    } else {
                        (lay.base + lay.addr[i]) as u32
                    },
                    s.align.trailing_zeros(),
                    reloff,
                    nreloc,
                    s.flags,
                    0,
                    0,
                    0,
                ],
            );
        }

        if let Some((major, minor)) = self.spec.macos_min {
            let minos = u32::from(major) << 16 | u32::from(minor) << 8;

            u32s(&mut h, &[LC_BUILD_VERSION, 24, PLATFORM_MACOS, minos, 0, 0]);
        }

        let symoff = u32::try_from(tab.at).map_err(|_| self.too_big("the symbol table offset"))?;
        let stroff = u32::try_from(tab.at + 16 * u64::from(tab.count))
            .map_err(|_| self.too_big("the string table offset"))?;
        let (locals, defined, undefined) = (
            groups.locals.len() as u32,
            groups.defined.len() as u32,
            groups.undefined.len() as u32,
        );

        u32s(
            &mut h,
            &[
                LC_SYMTAB,
                24,
                symoff,
                tab.count,
                stroff,
                tab.strings.len() as u32,
            ],
        );
        u32s(
            &mut h,
            &[
                LC_DYSYMTAB,
                80,
                0,
                locals,
                locals,
                defined,
                locals + defined,
                undefined,
            ],
        );
        u32s(&mut h, &[0; 12]);

        debug_assert_eq!(h.len() as u64, 32 + u64::from(lay.commands_size));
        Ok(h)
    }

    fn run_finish(&mut self, path: &Path) -> Result<(), ObjectError> {
        if let Some(e) = self.error.take() {
            return Err(e);
        }

        for s in &mut self.secs {
            s.data.seal().map_err(io_err(&s.data.path))?;
            s.rel.seal().map_err(io_err(&s.rel.path))?;
        }

        let lay = self.layout()?;
        let mut referenced = vec![0u64; (self.next_sym as usize).div_ceil(64)];

        self.fix_fields(&lay, &mut referenced)?;
        let groups = self.groups(&referenced)?;
        let mut index = vec![0u32; self.next_sym as usize];

        for (n, &id) in (0u32..).zip(
            groups
                .locals
                .iter()
                .chain(&groups.defined)
                .chain(&groups.undefined),
        ) {
            index[id as usize] = n;
        }

        let mut wr = Wr {
            w: BufWriter::new(File::create(path).map_err(io_err(path))?),
            pos: 0,
            path: path.to_path_buf(),
        };

        wr.pad_to(lay.base).map_err(io_err(path))?;
        self.copy_sections(&mut wr, &lay)?;
        let places = self.write_entries(&mut wr, &lay, &index)?;
        let tab = self.write_symtab(&mut wr, &lay, &groups)?;

        wr.put(&tab.strings).map_err(io_err(path))?;

        if wr.pos > u64::from(u32::MAX) {
            return Err(self.too_big("the file"));
        }

        let head = self.header(&lay, &places, &groups, &tab)?;

        wr.w.seek(SeekFrom::Start(0)).map_err(io_err(path))?;
        wr.w.write_all(&head).map_err(io_err(path))?;
        wr.w.flush().map_err(io_err(path))
    }
}

/// The DWARF section name Mach-O uses for `n` (`str_offsets` is shortened to fit 16 bytes).
fn dwarf_name(n: &str) -> String {
    let n = match n {
        "str_offsets" => "str_offs",
        other => other,
    };

    format!("__debug_{n}")
}

impl<'a> ObjectSink<'a> for MachoSink<'a> {
    fn spec(&self) -> &ObjectSpec {
        &self.spec
    }

    fn section(&mut self, kind: SectionKind<'_>, align: u32) -> SectionId {
        let (seg, name, flags) = match kind {
            SectionKind::Text => ("__TEXT".to_string(), "__text".to_string(), CODE_FLAGS),
            SectionKind::ReadOnly => ("__TEXT".into(), "__const".into(), 0),
            SectionKind::ReadOnlyRelocated => ("__DATA".into(), "__const".into(), 0),
            SectionKind::Data => ("__DATA".into(), "__data".into(), 0),
            SectionKind::Bss => ("__DATA".into(), "__bss".into(), S_ZEROFILL),
            SectionKind::Dwarf(n) => ("__DWARF".into(), dwarf_name(n), S_ATTR_DEBUG),
            SectionKind::EhFrame => (
                "__TEXT".into(),
                "__eh_frame".into(),
                S_COALESCED | S_ATTR_NO_TOC | S_ATTR_STRIP_STATIC_SYMS | S_ATTR_LIVE_SUPPORT,
            ),
            SectionKind::CompactUnwind => ("__LD".into(), "__compact_unwind".into(), S_ATTR_DEBUG),
            SectionKind::Named {
                name,
                code,
                ..
            } => {
                let flags = if code {
                    CODE_FLAGS
                } else {
                    0
                };

                match name.split_once(',') {
                    Some((seg, name)) => (seg.to_string(), name.to_string(), flags),
                    None if code => ("__TEXT".into(), name.to_string(), flags),
                    None => ("__DATA".into(), name.to_string(), flags),
                }
            }
            SectionKind::CodeViewSymbols
            | SectionKind::CodeViewTypes
            | SectionKind::Pdata
            | SectionKind::Xdata
            | SectionKind::Directives => {
                self.fail(ObjectError::Missing {
                    what: format!("{kind:?} is a COFF section, a Mach-O object has none"),
                });

                ("__DATA".into(), "__unused".into(), 0)
            }
        };

        if seg.len() > 16 || name.len() > 16 {
            self.fail(ObjectError::Missing {
                what: format!("the Mach-O section name `{seg},{name}` is longer than 16 bytes"),
            });
        }

        let align = u64::from(align.max(1)).next_power_of_two();

        if let Some(i) = self
            .secs
            .iter()
            .position(|s| s.seg == seg && s.name == name)
        {
            let s = &mut self.secs[i];

            s.align = s.align.max(align);

            return SectionId(i as u32);
        }

        let n = self.secs.len();
        let spool = |what: &str| Spool::new(self.dir.join(format!("{}-{n}.{what}", self.tag)));

        self.secs.push(Sec {
            seg,
            name,
            flags,
            align,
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

        if !self.secs[section.0 as usize].zerofill() {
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

        if !self.secs[section.0 as usize].zerofill() {
            self.spooled(section, |s| s.data.zeros(size));
        }

        at
    }

    fn symbol(&mut self, name: &str, binding: Binding, _kind: SymKind) -> SymId {
        let id = self.next_sym;
        let start = self.names.len() as u32;

        self.names.push_str(name);
        self.next_sym += 1;
        self.runs.push(Run {
            base: id,
            count: 1,
            binding,
            names: Names::One {
                start,
                len: name.len() as u32,
            },
        });
        SymId(id)
    }

    fn local_symbols(&mut self, count: u32, _kind: SymKind, name: SymbolNames<'a>) -> SymId {
        let id = self.next_sym;

        self.next_sym += count;
        self.runs.push(Run {
            base: id,
            count,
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
        let by_section = matches!(target, RelocTarget::Section(_));
        let Some(fix) = fix_for(self.spec.machine, kind, by_section, addend) else {
            self.fail(ObjectError::NoRelocation {
                kind,
                format: self.spec.format,
                machine: self.spec.machine,
            });

            return;
        };
        let (target, ty) = match target {
            RelocTarget::Sym(s) => (s.0, fix as u32),
            RelocTarget::Section(s) => (s.0, fix as u32 | SECTION_TARGET),
        };
        let rec = Rec {
            off: offset,
            addend,
            target,
            ty,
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
