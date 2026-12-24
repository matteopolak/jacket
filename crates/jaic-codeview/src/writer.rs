//! The `CodeView` records: `.debug$S` (procedures, lexical blocks, variables,
//! globals, line tables, file table) and `.debug$T` (types), from the same line and scope data
//! as the DWARF of `jaic-dwarf`. The records follow what LLVM's `CodeView` writer gives the
//! LLVM backend's `-O0` builds (`docs/targets/debug-info.md`): type names are the natvis ones
//! (`jaic_native::codeview_names`), Jai's scalar names are `S_UDT` aliases of the simple types,
//! and structs are referred to through forward declarations, completed after their fields.
//!
//! The linker merges each object's types into the PDB; every address is a section-relative
//! relocation (`SECREL`) and a section index (`SECTION`) against the symbol it points into.
#![allow(
    clippy::disallowed_methods,
    reason = "CodeView is little-endian on every target it is written for, Windows on x86-64 and arm64"
)]

use jaic::fxhash::HashMap;
use jaic::ir::{DebugTypeKind, Program};
use jaic_dwarf::{FuncDebug, absolute_path};
use jaic_native::codeview_names::codeview_name;
use jaic_object::{Machine, ObjectSink, RelocKind, RelocTarget, SectionKind, SymId};

const SIGNATURE: u32 = 4;

// Subsections of `.debug$S`.
pub(crate) const DEBUG_S_SYMBOLS: u32 = 0xf1;
const DEBUG_S_LINES: u32 = 0xf2;
const DEBUG_S_STRINGTABLE: u32 = 0xf3;
const DEBUG_S_FILECHKSMS: u32 = 0xf4;

// Symbol records.
const S_END: u16 = 0x0006;
const S_FRAMEPROC: u16 = 0x1012;
const S_OBJNAME: u16 = 0x1101;
const S_BLOCK32: u16 = 0x1103;
const S_UDT: u16 = 0x1108;
const S_LDATA32: u16 = 0x110c;
const S_GDATA32: u16 = 0x110d;
const S_COMPILE3: u16 = 0x113c;
const S_LOCAL: u16 = 0x113e;
const S_DEFRANGE_FRAMEPOINTER_REL: u16 = 0x1142;
const S_LPROC32_ID: u16 = 0x1146;
const S_GPROC32_ID: u16 = 0x1147;
const S_BUILDINFO: u16 = 0x114c;
const S_PROC_ID_END: u16 = 0x114f;
const S_DEFRANGE_REGISTER_REL: u16 = 0x1145;
const S_DEFRANGE_REGISTER_REL_INDIR: u16 = 0x1177;

// Type records.
const LF_POINTER: u16 = 0x1002;
const LF_PROCEDURE: u16 = 0x1008;
const LF_ARGLIST: u16 = 0x1201;
const LF_FIELDLIST: u16 = 0x1203;
const LF_INDEX: u16 = 0x1404;
const LF_ENUMERATE: u16 = 0x1502;
const LF_ARRAY: u16 = 0x1503;
const LF_STRUCTURE: u16 = 0x1505;
const LF_UNION: u16 = 0x1506;
const LF_ENUM: u16 = 0x1507;
const LF_MEMBER: u16 = 0x150d;
const LF_FUNC_ID: u16 = 0x1601;
const LF_BUILDINFO: u16 = 0x1603;
const LF_STRING_ID: u16 = 0x1605;
const LF_UDT_SRC_LINE: u16 = 0x1606;

// Numeric leaves, for values that do not fit below 0x8000.
const LF_CHAR: u16 = 0x8000;
const LF_SHORT: u16 = 0x8001;
const LF_USHORT: u16 = 0x8002;
const LF_LONG: u16 = 0x8003;
const LF_ULONG: u16 = 0x8004;
const LF_QUADWORD: u16 = 0x8009;
const LF_UQUADWORD: u16 = 0x800a;

// Simple types.
const T_VOID: u32 = 0x0003;
const T_64PVOID: u32 = 0x0603;
const T_UINT8: u32 = 0x0023;
/// The mode bits of a 64-bit pointer to a simple type.
const NEAR64: u32 = 0x0600;

/// `CV_AMD64_RBP`.
const CV_REG_RBP: u16 = 334;
/// `CV_ARM64_FP`, register `x29`.
const CV_REG_ARM64_FP: u16 = 79;
/// `CV_CFL_AMD64`, the machine of `S_COMPILE3` for x86-64.
const CV_CPU_X64: u16 = 0xd0;
/// `CV_CFL_ARM64`.
const CV_CPU_ARM64: u16 = 0xf6;
/// `CV_PFLAG_NOFPO | CV_PFLAG_OPTDBGINFO`, as LLVM marks every procedure with a frame pointer.
const PROC_FLAGS: u8 = 0x81;
/// `S_FRAMEPROC` flags: safe buffers, and locals and parameters addressed from `rbp`.
const FRAME_FLAGS: u32 = 0x2000 | (2 << 14) | (2 << 16);
/// `S_FRAMEPROC` flags on arm64, as LLVM writes them: variables name their base register in
/// each range, so the frame record names none.
const FRAME_FLAGS_ARM64: u32 = 0x2000 | (1 << 14) | (1 << 16);
const PUBLIC: u16 = 3;
const FORWARD_REF: u16 = 0x80;
const NESTED: u16 = 0x08;

/// The longest code range one `S_DEFRANGE_*` record covers.
const MAX_RANGE: u32 = 0xffff;
/// A field list longer than this continues in another (`LF_INDEX`).
const MAX_FIELD_LIST: usize = 0xff00;
/// Names are cut to this many bytes: a record holds at most 64 KiB.
const MAX_NAME: usize = 0xf000;

/// A section's bytes and its relocations: (offset, symbol, addend, kind).
#[derive(Default)]
pub(crate) struct Section {
    data: Vec<u8>,
    relocs: Vec<(u64, SymId, i64, RelocKind)>,
    /// Where the open subsection's length goes.
    subsection: Option<usize>,
    /// Where the open symbol record's length goes.
    record: Option<usize>,
}

impl Section {
    fn u8(&mut self, v: u8) {
        self.data.push(v);
    }

    fn u16(&mut self, v: u16) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    fn i32(&mut self, v: i32) {
        self.data.extend_from_slice(&v.to_le_bytes());
    }

    fn name(&mut self, s: &str) {
        self.data.extend_from_slice(truncated(s).as_bytes());
        self.data.push(0);
    }

    /// The section offset of `symbol` + `addend`, then its section index.
    fn address(&mut self, symbol: SymId, addend: u32) {
        let at = self.data.len() as u64;

        self.relocs
            .push((at, symbol, i64::from(addend), RelocKind::CoffSecRel32));
        self.u32(0);
        self.relocs
            .push((at + 4, symbol, 0, RelocKind::CoffSection16));
        self.u16(0);
    }

    pub(crate) fn begin_subsection(&mut self, kind: u32) {
        self.u32(kind);
        self.subsection = Some(self.data.len());
        self.u32(0);
    }

    /// Close the subsection: its length, then zeros to a multiple of 4.
    pub(crate) fn end_subsection(&mut self) {
        let at = self.subsection.take().expect("an open subsection");
        let len = (self.data.len() - at - 4) as u32;

        self.data[at..at + 4].copy_from_slice(&len.to_le_bytes());

        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
    }

    fn begin_symbol(&mut self, kind: u16) {
        self.record = Some(self.data.len());
        self.u16(0);
        self.u16(kind);
    }

    /// Close the symbol record, padded with zeros to a multiple of 4 as LLVM writes them.
    fn end_symbol(&mut self) {
        let at = self.record.take().expect("an open symbol record");

        while !(self.data.len() - at).is_multiple_of(4) {
            self.data.push(0);
        }

        let len = (self.data.len() - at - 2) as u16;

        self.data[at..at + 2].copy_from_slice(&len.to_le_bytes());
    }

    fn symbol(&mut self, kind: u16, body: impl FnOnce(&mut Section)) {
        self.begin_symbol(kind);
        body(self);
        self.end_symbol();
    }

    /// Append `other`, moving its relocations.
    pub(crate) fn append(&mut self, other: Section) {
        let base = self.data.len() as u64;

        self.data.extend_from_slice(&other.data);
        self.relocs.extend(
            other
                .relocs
                .into_iter()
                .map(|(at, s, addend, typ)| (at + base, s, addend, typ)),
        );
    }
}

/// `s`, cut at a character boundary to fit in a record.
fn truncated(s: &str) -> &str {
    if s.len() <= MAX_NAME {
        return s;
    }

    let mut end = MAX_NAME;

    while !s.is_char_boundary(end) {
        end -= 1;
    }

    &s[..end]
}

/// A type record body being built (the leaf kind first).
struct Rec(Vec<u8>);

impl Rec {
    fn new(leaf: u16) -> Rec {
        Rec(leaf.to_le_bytes().to_vec())
    }

    fn u16(mut self, v: u16) -> Rec {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    fn u32(mut self, v: u32) -> Rec {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    fn u8(mut self, v: u8) -> Rec {
        self.0.push(v);
        self
    }

    fn name(mut self, s: &str) -> Rec {
        self.0.extend_from_slice(truncated(s).as_bytes());
        self.0.push(0);
        self
    }

    fn unsigned(mut self, v: u64) -> Rec {
        numeric_unsigned(&mut self.0, v);
        self
    }
}

fn numeric_unsigned(out: &mut Vec<u8>, v: u64) {
    if v < 0x8000 {
        out.extend_from_slice(&(v as u16).to_le_bytes());
    } else if let Ok(v) = u16::try_from(v) {
        out.extend_from_slice(&LF_USHORT.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    } else if let Ok(v) = u32::try_from(v) {
        out.extend_from_slice(&LF_ULONG.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    } else {
        out.extend_from_slice(&LF_UQUADWORD.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn numeric_signed(out: &mut Vec<u8>, v: i64) {
    if v >= 0 {
        numeric_unsigned(out, v as u64);
    } else if let Ok(v) = i8::try_from(v) {
        out.extend_from_slice(&LF_CHAR.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    } else if let Ok(v) = i16::try_from(v) {
        out.extend_from_slice(&LF_SHORT.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    } else if let Ok(v) = i32::try_from(v) {
        out.extend_from_slice(&LF_LONG.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    } else {
        out.extend_from_slice(&LF_QUADWORD.to_le_bytes());
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Pad a field list member to 4 bytes with `LF_PAD` bytes (members start 4 bytes into the
/// record, after its length and leaf).
fn pad_member(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        let left = 4 - out.len() % 4;

        out.push(0xf0 | left as u8);
    }
}

/// A type: its index where types refer to it, and where variables and `S_UDT` do (a struct's
/// complete record rather than its forward declaration).
#[derive(Clone, Copy)]
struct Ty {
    reference: u32,
    complete: u32,
}

pub(crate) struct Writer<'p> {
    program: &'p Program,
    machine: Machine,
    producer: String,
    /// `.debug$T` after its signature.
    types: Vec<u8>,
    next_type: u32,
    /// Type records written, by their bytes.
    records: HashMap<Vec<u8>, u32>,
    described: HashMap<u32, Option<Ty>>,
    /// `S_UDT`s: (name, type index).
    udts: Vec<(String, u32)>,
    strings: Vec<u8>,
    string_offsets: HashMap<String, u32>,
    /// `DEBUG_S_FILECHKSMS` entries: string table offset and MD5 of the file when it could be
    /// read, by program file.
    files: Vec<(u32, Option<[u8; 16]>)>,
    /// Bytes of the entries so far: the next one's offset in the subsection.
    files_len: u32,
    file_ids: HashMap<u32, u32>,
    /// `void ()`, every procedure's type (as LLVM's for Jai procedures).
    /// The argument list of every procedure type: the debugger reads parameters from the
    /// symbols.
    no_args: u32,
    /// The compile unit's file, as an `LF_STRING_ID`.
    cu_file: u32,
}

impl<'p> Writer<'p> {
    pub(crate) fn new(program: &'p Program, machine: Machine, producer: &str) -> Writer<'p> {
        let mut w = Writer {
            program,
            machine,
            producer: producer.to_string(),
            types: Vec::new(),
            next_type: 0x1000,
            records: HashMap::default(),
            described: HashMap::default(),
            udts: Vec::new(),
            strings: vec![0],
            string_offsets: HashMap::default(),
            files: Vec::new(),
            files_len: 0,
            file_ids: HashMap::default(),
            no_args: 0,
            cu_file: 0,
        };

        w.no_args = w.record(Rec::new(LF_ARGLIST).u32(0));

        let main_file = program
            .funcs
            .iter()
            .flatten()
            .find(|f| f.name == "main")
            .map_or(0, |f| f.source_file);
        let cu = absolute_path(program, main_file);

        w.cu_file = w.record(Rec::new(LF_STRING_ID).u32(0).name(&cu.to_string_lossy()));
        w
    }

    /// The index of the type record `rec`, written once.
    fn record(&mut self, rec: Rec) -> u32 {
        if let Some(&i) = self.records.get(&rec.0) {
            return i;
        }

        let index = self.write_record(&rec.0);

        self.records.insert(rec.0, index);
        index
    }

    /// Write a type record that is never shared (a forward declaration's completion).
    fn write_record(&mut self, body: &[u8]) -> u32 {
        let mut body = body.to_vec();

        // The record, its 2-byte length included, ends on a multiple of 4.
        while !(body.len() + 2).is_multiple_of(4) {
            let left = 4 - (body.len() + 2) % 4;

            body.push(0xf0 | left as u8);
        }

        self.types
            .extend_from_slice(&(body.len() as u16).to_le_bytes());
        self.types.extend_from_slice(&body);
        let index = self.next_type;

        self.next_type += 1;
        index
    }

    /// The offset of `s` in the string table.
    fn string(&mut self, s: &str) -> u32 {
        if let Some(&o) = self.string_offsets.get(s) {
            return o;
        }

        let o = self.strings.len() as u32;

        self.strings.extend_from_slice(s.as_bytes());
        self.strings.push(0);
        self.string_offsets.insert(s.to_string(), o);
        o
    }

    /// The file table offset of program file `id`.
    fn file(&mut self, id: u32) -> u32 {
        if let Some(&f) = self.file_ids.get(&id) {
            return f;
        }

        let path = absolute_path(self.program, id);
        let name = self.string(&path.to_string_lossy());
        let f = self.files_len;
        let digest = std::fs::read(&path)
            .ok()
            .map(|bytes| crate::md5::md5(&bytes));

        // An entry is the name, the digest's size and kind, the digest, padded to four bytes.
        self.files_len += if digest.is_some() {
            24
        } else {
            8
        };
        self.files.push((name, digest));
        self.file_ids.insert(id, f);
        f
    }

    /// The `CodeView` number of the frame-pointer register.
    fn frame_register(&self) -> u16 {
        match self.machine {
            Machine::A64 => CV_REG_ARM64_FP,
            _ => CV_REG_RBP,
        }
    }

    /// `S_OBJNAME`, `S_COMPILE3` and `S_BUILDINFO`.
    pub(crate) fn header(&mut self, out: &mut Section) {
        let cwd = std::env::current_dir().map_or_default(|d| d.to_string_lossy().into_owned());
        let cwd = self.record(Rec::new(LF_STRING_ID).u32(0).name(&cwd));
        let empty = self.record(Rec::new(LF_STRING_ID).u32(0).name(""));
        let info = self.record(
            Rec::new(LF_BUILDINFO)
                .u16(5)
                .u32(cwd)
                .u32(empty)
                .u32(self.cu_file)
                .u32(empty)
                .u32(empty),
        );
        let version: Vec<u16> = env!("CARGO_PKG_VERSION")
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .chain(std::iter::repeat(0))
            .take(4)
            .collect();

        let machine = match self.machine {
            Machine::A64 => CV_CPU_ARM64,
            _ => CV_CPU_X64,
        };
        let producer = self.producer.clone();

        out.begin_subsection(DEBUG_S_SYMBOLS);
        out.symbol(S_OBJNAME, |s| {
            s.u32(0);
            s.name("");
        });
        out.symbol(S_COMPILE3, |s| {
            // Language C, no flags.
            s.u32(0);
            s.u16(machine);

            for _ in 0..4 {
                s.u16(0);
            }

            for &v in &version {
                s.u16(v);
            }

            s.name(&producer);
        });
        out.symbol(S_BUILDINFO, |s| s.u32(info));
        out.end_subsection();
    }

    pub(crate) fn function(
        &mut self,
        out: &mut Section,
        place: SymId,
        external: bool,
        f: &FuncDebug,
    ) {
        let Some(func) = self.program.funcs[f.index].as_ref() else {
            return;
        };
        let debug = func.debug.as_deref();
        let source = debug
            .map(|d| d.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(f.name.as_str());
        // A polymorphic instance is `name#key` (its display name): the key tells instances apart in
        // the `.pdb`, which keeps no other symbol names.
        let name = if f
            .name
            .strip_prefix(source)
            .is_some_and(|rest| rest.starts_with('#'))
        {
            f.name.clone()
        } else {
            source.to_string()
        };
        let result = debug
            .and_then(|d| d.result)
            .and_then(|key| self.ty(key))
            .map_or(T_VOID, |t| t.reference);
        let proc_type = self.record(
            Rec::new(LF_PROCEDURE)
                .u32(result)
                .u8(0)
                .u8(0)
                .u16(0)
                .u32(self.no_args),
        );
        let id = self.record(Rec::new(LF_FUNC_ID).u32(0).u32(proc_type).name(&name));

        out.begin_subsection(DEBUG_S_SYMBOLS);
        out.symbol(
            if external {
                S_GPROC32_ID
            } else {
                S_LPROC32_ID
            },
            |s| {
                // Parent, end and next: the linker fills them in.
                s.u32(0);
                s.u32(0);
                s.u32(0);
                s.u32(f.size);
                s.u32(0);
                s.u32(0);
                s.u32(id);
                s.address(place, 0);
                s.u8(PROC_FLAGS);
                s.name(&name);
            },
        );
        let machine = self.machine;

        out.symbol(S_FRAMEPROC, |s| {
            s.u32(f.frame_size);

            for _ in 0..4 {
                s.u32(0);
            }

            s.u16(0);
            s.u32(match machine {
                Machine::A64 => FRAME_FLAGS_ARM64,
                _ => FRAME_FLAGS,
            });
        });

        if let Some(debug) = debug {
            self.scopes(out, debug, f, place);
        }

        out.symbol(S_PROC_ID_END, |_| {});
        out.end_subsection();
        self.lines(out, f, place, func);
    }

    /// The variables of each scope, in `S_BLOCK32`s for the lexical blocks that have one range
    /// of code and variables in them or their blocks (as LLVM keeps them); the variables of any
    /// other block belong to the nearest enclosing one that is written.
    fn scopes(
        &mut self,
        out: &mut Section,
        debug: &jaic::ir::FuncDebug,
        f: &FuncDebug,
        place: SymId,
    ) {
        let n = debug.scopes.len().max(1);
        let parent = |s: usize| {
            debug
                .scopes
                .get(s)
                .map_or(0, |p| p.parent as usize)
                .min(n - 1)
        };
        // Each scope's code, its nested scopes' included.
        let mut code: Vec<Vec<(u32, u32)>> = vec![Vec::new(); n];

        for &(from, to, loc) in &f.ranges {
            let Some(at) = f.locs.get(loc as usize) else {
                continue;
            };
            let mut s = at.scope as usize;

            for _ in 0..n {
                if s >= n || s == 0 {
                    break;
                }

                match code[s].last_mut() {
                    Some(last) if last.1 == from => last.1 = to,
                    _ => code[s].push((from, to)),
                }

                let p = parent(s);

                if p == s {
                    break;
                }

                s = p;
            }
        }

        // A block is one range when the gaps between its pieces hold no positioned code of
        // another scope (only untagged code, such as a check's call).
        let mut starts: Vec<u32> = f.ranges.iter().map(|r| r.0).collect();

        starts.sort_unstable();

        for pieces in &mut code {
            let mut joined: Vec<(u32, u32)> = Vec::with_capacity(pieces.len());

            for &(from, to) in pieces.iter() {
                if let Some(last) = joined.last_mut() {
                    let at = starts.partition_point(|&s| s < last.1);

                    if starts.get(at).is_none_or(|&s| s >= from) {
                        last.1 = to;
                        continue;
                    }
                }

                joined.push((from, to));
            }

            *pieces = joined;
        }

        // Which scopes (or their nested ones) hold a variable that has a home.
        let mut used = vec![false; n];

        for (var, home) in debug.vars.iter().zip(&f.vars) {
            if home.is_none() {
                continue;
            }

            let mut s = (var.scope as usize).min(n - 1);

            for _ in 0..n {
                used[s] = true;

                if s == 0 {
                    break;
                }

                s = parent(s);
            }
        }

        let block = |s: usize| s > 0 && used[s] && code[s].len() == 1;
        // The written block each scope's variables go to (0: the procedure).
        let home_of = |s: usize| {
            let mut s = s.min(n - 1);

            for _ in 0..n {
                if s == 0 || block(s) {
                    return s;
                }

                s = parent(s);
            }

            0
        };
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];

        for s in 1..n {
            if block(s) {
                children[home_of(parent(s))].push(s);
            }
        }

        let body = f.ranges.first().map_or(0, |r| r.0);

        self.scope(
            out,
            debug,
            f,
            place,
            0,
            (body, f.size),
            &children,
            &code,
            &home_of,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn scope(
        &mut self,
        out: &mut Section,
        debug: &jaic::ir::FuncDebug,
        f: &FuncDebug,
        place: SymId,
        s: usize,
        range: (u32, u32),
        children: &[Vec<usize>],
        code: &[Vec<(u32, u32)>],
        home_of: &dyn Fn(usize) -> usize,
    ) {
        for (var, home) in debug.vars.iter().zip(&f.vars) {
            let Some((offset, deref)) = *home else {
                continue;
            };

            if home_of(var.scope as usize) != s {
                continue;
            }

            let Some(ty) = self.ty(var.ty) else {
                continue;
            };

            out.symbol(S_LOCAL, |o| {
                o.u32(ty.complete);
                o.u16(u16::from(var.arg > 0));
                o.name(&var.name);
            });
            let offset = offset as i32;
            let frame_register = self.frame_register();
            let arm = self.machine == Machine::A64;
            let mut from = range.0;

            while from < range.1 {
                let len = (range.1 - from).min(MAX_RANGE);

                if deref {
                    out.symbol(S_DEFRANGE_REGISTER_REL_INDIR, |o| {
                        o.u16(frame_register);
                        o.u16(0);
                        o.i32(offset);
                        o.u32(0);
                        o.address(place, from);
                        o.u16(len as u16);
                    });
                } else if arm {
                    out.symbol(S_DEFRANGE_REGISTER_REL, |o| {
                        o.u16(frame_register);
                        o.u16(0);
                        o.i32(offset);
                        o.address(place, from);
                        o.u16(len as u16);
                    });
                } else {
                    out.symbol(S_DEFRANGE_FRAMEPOINTER_REL, |o| {
                        o.i32(offset);
                        o.address(place, from);
                        o.u16(len as u16);
                    });
                }

                from += len;
            }
        }

        for &c in &children[s] {
            let (from, to) = code[c][0];

            out.symbol(S_BLOCK32, |o| {
                o.u32(0);
                o.u32(0);
                o.u32(to - from);
                o.address(place, from);
                o.name("");
            });
            self.scope(out, debug, f, place, c, (from, to), children, code, home_of);
            out.symbol(S_END, |_| {});
        }
    }

    /// The function's line table: the prologue at the line of the first statement, then a row
    /// per change of position; code tagged with no position is line 0, as in the DWARF.
    fn lines(&mut self, out: &mut Section, f: &FuncDebug, place: SymId, func: &jaic::ir::Func) {
        let first = f.first_line;
        let line = func
            .debug
            .as_deref()
            .map_or_else(|| first.unwrap_or(0), |d| d.line);
        let mut rows: Vec<(u32, u32, u32, u32)> =
            vec![(0, func.source_file, first.unwrap_or(line), 0)];
        let mut end = 0;
        let mut last = None;

        for &(from, to, loc) in &f.ranges {
            let Some(at) = f.locs.get(loc as usize) else {
                continue;
            };

            if from > end && end > 0 && last.is_some() {
                let file = rows.last().map_or(func.source_file, |r| r.1);

                rows.push((end, file, 0, 0));
                last = None;
            }

            if last != Some((at.file, at.line, at.col)) {
                rows.push((from, at.file, at.line, at.col));
                last = Some((at.file, at.line, at.col));
            }

            end = to;
        }

        // A row at an offset another follows at is overwritten by it.
        let mut merged: Vec<(u32, u32, u32, u32)> = Vec::with_capacity(rows.len());

        for r in rows {
            match merged.last_mut() {
                Some(prev) if prev.0 == r.0 => *prev = r,
                _ => merged.push(r),
            }
        }

        out.begin_subsection(DEBUG_S_LINES);
        out.address(place, 0);
        // Columns follow the lines.
        out.u16(1);
        out.u32(f.size);
        let mut k = 0;

        while k < merged.len() {
            let file = merged[k].1;
            let mut j = k;

            while j < merged.len() && merged[j].1 == file {
                j += 1;
            }

            let n = (j - k) as u32;

            out.u32(self.file(file));
            out.u32(n);
            out.u32(12 + 12 * n);

            for &(offset, _, line, _) in &merged[k..j] {
                out.u32(offset);
                out.u32(line & 0x00ff_ffff);
            }

            for &(_, _, _, col) in &merged[k..j] {
                out.u16(col.min(0xffff) as u16);
                out.u16(0);
            }

            k = j;
        }

        out.end_subsection();
    }

    pub(crate) fn global(
        &mut self,
        out: &mut Section,
        place: SymId,
        external: bool,
        g: &jaic::ir::DebugGlobal,
    ) {
        let Some(ty) = self.ty(g.ty) else {
            return;
        };

        out.symbol(
            if external {
                S_GDATA32
            } else {
                S_LDATA32
            },
            |o| {
                o.u32(ty.complete);
                o.address(place, 0);
                o.name(&g.name);
            },
        );
    }

    /// A simple type index, as LLVM maps DWARF base types to them.
    fn simple(kind: &DebugTypeKind, name: &str, size: u64) -> Option<u32> {
        Some(match kind {
            DebugTypeKind::Bool => match size {
                1 => 0x30,
                2 => 0x31,
                4 => 0x32,
                8 => 0x33,
                _ => return None,
            },
            DebugTypeKind::Char => {
                if name == "char" {
                    0x70
                } else {
                    0x20
                }
            }
            DebugTypeKind::Int {
                signed: true,
            } => match size {
                1 => 0x10,
                2 => 0x11,
                4 => 0x74,
                8 => 0x13,
                16 => 0x14,
                _ => return None,
            },
            DebugTypeKind::Int {
                signed: false,
            } => match size {
                1 => 0x20,
                2 => 0x21,
                4 => 0x75,
                8 => 0x23,
                16 => 0x24,
                _ => return None,
            },
            DebugTypeKind::Float => match size {
                2 => 0x46,
                4 => 0x40,
                8 => 0x41,
                10 => 0x42,
                16 => 0x43,
                _ => return None,
            },
            _ => return None,
        })
    }

    /// The type for a `Program::debug_types` key (`None`: no storage, as `void`).
    fn ty(&mut self, key: u32) -> Option<Ty> {
        if let Some(&t) = self.described.get(&key) {
            return t;
        }

        let program = self.program;
        let Some(t) = program.debug_types.get(&key) else {
            self.described.insert(key, None);
            return None;
        };
        let name = codeview_name(&t.name);
        let simple = |index: u32| {
            Some(Ty {
                reference: index,
                complete: index,
            })
        };
        let ty = match &t.kind {
            DebugTypeKind::Void => None,
            kind @ (DebugTypeKind::Bool | DebugTypeKind::Char) => {
                Self::simple(kind, &t.name, t.size).and_then(simple)
            }
            kind @ (DebugTypeKind::Int {
                ..
            }
            | DebugTypeKind::Float) => {
                // Shown by its Jai name: the `S_UDT` of a typedef over the simple type.
                let index = Self::simple(kind, &t.name, t.size);

                if let Some(index) = index {
                    self.udts.push((name, index));
                }

                index.and_then(simple)
            }
            DebugTypeKind::Pointer(p) => {
                let index = match self.ty(*p) {
                    None => T_64PVOID,
                    Some(p) if p.reference < 0x1000 => NEAR64 | p.reference,
                    Some(p) => {
                        self.record(Rec::new(LF_POINTER).u32(p.reference).u32(0xc | (8 << 13)))
                    }
                };

                simple(index)
            }
            DebugTypeKind::Typedef(base) => {
                let described = self.ty(*base);

                if let Some(b) = described
                    && self.names_storage(*base)
                {
                    self.udts.push((name, b.complete));
                }

                described
            }
            DebugTypeKind::Array {
                elem, ..
            } => self.ty(*elem).map(|e| {
                let index = self.record(
                    Rec::new(LF_ARRAY)
                        .u32(e.reference)
                        .u32(T_UINT8)
                        .unsigned(t.size)
                        .name(""),
                );

                Ty {
                    reference: index,
                    complete: index,
                }
            }),
            DebugTypeKind::Enum {
                base,
                members,
                flags,
            } => {
                let base_type = program.debug_types.get(base);
                let mut under = self.ty(*base).map_or(T_VOID, |b| b.complete);

                // An `enum_flags` names its base `enum_flags <base>` (docs/targets/debugger-visualizers.md).
                if *flags && under != T_VOID {
                    let base_name = base_type.map_or("", |t| t.name.as_str());

                    self.udts.push((format!("enum_flags {base_name}"), under));
                }

                if under == T_VOID {
                    under = 0x75;
                }

                let unsigned = matches!(
                    base_type.map(|t| &t.kind),
                    Some(DebugTypeKind::Int {
                        signed: false
                    })
                );
                let entries: Vec<Vec<u8>> = members
                    .iter()
                    .map(|(member, value)| {
                        let mut m = LF_ENUMERATE.to_le_bytes().to_vec();

                        m.extend_from_slice(&PUBLIC.to_le_bytes());

                        if unsigned {
                            numeric_unsigned(&mut m, *value as u64);
                        } else {
                            numeric_signed(&mut m, *value);
                        }

                        m.extend_from_slice(truncated(member).as_bytes());
                        m.push(0);
                        pad_member(&mut m);
                        m
                    })
                    .collect();
                let fields = self.field_list(entries);
                let qualified = self.qualified(t, &name);
                let options = if t.scope.is_some() {
                    NESTED
                } else {
                    0
                };
                let index = self.record(
                    Rec::new(LF_ENUM)
                        .u16(members.len().min(0xffff) as u16)
                        .u16(options)
                        .u32(under)
                        .u32(fields)
                        .name(&qualified),
                );

                self.source_line(index);
                simple(index)
            }
            DebugTypeKind::Struct {
                fields,
                union,
                ..
            } => {
                // Describing the owner can reach this struct through the owner's fields; then
                // it is done.
                let qualified = self.qualified(t, &name);

                if let Some(&done) = self.described.get(&key) {
                    return done;
                }

                let leaf = if *union {
                    LF_UNION
                } else {
                    LF_STRUCTURE
                };
                let options = if t.scope.is_some() {
                    NESTED
                } else {
                    0
                };
                let head = |count: u16, options: u16, list: u32, size: u64| {
                    let rec = Rec::new(leaf).u16(count).u16(options).u32(list);
                    let rec = if *union {
                        rec
                    } else {
                        rec.u32(0).u32(0)
                    };

                    rec.unsigned(size).name(&qualified)
                };
                let forward = self.record(head(0, options | FORWARD_REF, 0, 0));

                // Fields pointing back to the struct refer to the forward declaration.
                self.described.insert(
                    key,
                    Some(Ty {
                        reference: forward,
                        complete: forward,
                    }),
                );
                let mut members = Vec::with_capacity(fields.len());

                for field in fields {
                    let Some(fty) = self.ty(field.ty) else {
                        continue;
                    };
                    let mut m = LF_MEMBER.to_le_bytes().to_vec();

                    m.extend_from_slice(&PUBLIC.to_le_bytes());
                    m.extend_from_slice(&fty.reference.to_le_bytes());
                    numeric_unsigned(&mut m, field.offset);
                    m.extend_from_slice(truncated(&field.name).as_bytes());
                    m.push(0);
                    pad_member(&mut m);
                    members.push(m);
                }

                let count = members.len().min(0xffff) as u16;
                let list = self.field_list(members);
                let complete = self.write_record(&head(count, options, list, t.size).0);

                self.source_line(complete);
                self.udts.push((qualified, complete));
                Some(Ty {
                    reference: forward,
                    complete,
                })
            }
        };

        self.described.insert(key, ty);
        ty
    }

    /// Whether a typedef of type `key` gets an `S_UDT`: LLVM writes none for one that ends,
    /// through typedefs and pointers, at `void` (`Code`, procedure types).
    fn names_storage(&self, key: u32) -> bool {
        let mut key = key;

        for _ in 0..64 {
            match self.program.debug_types.get(&key).map(|t| &t.kind) {
                None | Some(DebugTypeKind::Void) => return false,
                Some(DebugTypeKind::Typedef(b) | DebugTypeKind::Pointer(b)) => key = *b,
                Some(_) => return true,
            }
        }

        false
    }

    /// `name` inside its owner's name, for a struct declared in another's body.
    fn qualified(&mut self, t: &jaic::ir::DebugType, name: &str) -> String {
        let Some(owner) = t.scope else {
            return name.to_string();
        };

        self.ty(owner);
        let owner_name = self.program.debug_types.get(&owner).map_or_default(|o| {
            let base = codeview_name(&o.name);

            self.qualified(o, &base)
        });

        if owner_name.is_empty() {
            name.to_string()
        } else {
            format!("{owner_name}::{name}")
        }
    }

    /// An `LF_FIELDLIST` of `members` (each padded), continued through `LF_INDEX` records when
    /// it is too long for one.
    fn field_list(&mut self, members: Vec<Vec<u8>>) -> u32 {
        let mut chunks: Vec<Vec<u8>> = vec![Vec::new()];

        for m in members {
            let last = chunks.last_mut().expect("a chunk");

            if !last.is_empty() && last.len() + m.len() > MAX_FIELD_LIST {
                chunks.push(Vec::new());
            }

            chunks.last_mut().expect("a chunk").extend_from_slice(&m);
        }

        // The last part first: each earlier one ends by naming the next.
        let mut next = None;

        for chunk in chunks.into_iter().rev() {
            let mut body = LF_FIELDLIST.to_le_bytes().to_vec();

            body.extend_from_slice(&chunk);

            if let Some(n) = next {
                body.extend_from_slice(&LF_INDEX.to_le_bytes());
                body.extend_from_slice(&0u16.to_le_bytes());
                body.extend_from_slice(&u32::to_le_bytes(n));
            }

            next = Some(self.record(Rec(body)));
        }

        next.expect("a field list")
    }

    /// `LF_UDT_SRC_LINE` for a complete type: the compile unit's file, line 0, as LLVM writes it
    /// for types with no declaration line.
    fn source_line(&mut self, index: u32) {
        let file = self.cu_file;

        self.record(Rec::new(LF_UDT_SRC_LINE).u32(index).u32(file).u32(0));
    }

    /// Write `.debug$S` and `.debug$T` into `object`.
    pub(crate) fn finish(mut self, object: &mut dyn ObjectSink<'_>, mut symbols: Section) {
        let udts = std::mem::take(&mut self.udts);

        if !udts.is_empty() {
            let mut seen: jaic::fxhash::HashSet<(String, u32)> = jaic::fxhash::HashSet::default();

            symbols.begin_subsection(DEBUG_S_SYMBOLS);

            for (name, index) in udts {
                if seen.insert((name.clone(), index)) {
                    symbols.symbol(S_UDT, |s| {
                        s.u32(index);
                        s.name(&name);
                    });
                }
            }

            symbols.end_subsection();
        }

        symbols.begin_subsection(DEBUG_S_FILECHKSMS);

        for &(name, digest) in &self.files {
            symbols.u32(name);

            // Kind 1 is MD5, as clang writes it; a file that could not be read has no checksum.
            if let Some(digest) = digest {
                symbols.u8(16);
                symbols.u8(1);

                for byte in digest {
                    symbols.u8(byte);
                }
            } else {
                symbols.u8(0);
                symbols.u8(0);
            }

            symbols.u16(0);
        }

        symbols.end_subsection();
        symbols.begin_subsection(DEBUG_S_STRINGTABLE);
        symbols.data.extend_from_slice(&self.strings);
        symbols.end_subsection();
        let mut data = SIGNATURE.to_le_bytes().to_vec();

        data.extend_from_slice(&symbols.data);
        let section = object.section(SectionKind::CodeViewSymbols, 4);

        object.append(section, &data, 4);

        for (offset, symbol, addend, kind) in symbols.relocs {
            object.reloc(section, offset + 4, kind, RelocTarget::Sym(symbol), addend);
        }

        let mut types = SIGNATURE.to_le_bytes().to_vec();

        types.extend_from_slice(&self.types);
        let section = object.section(SectionKind::CodeViewTypes, 4);

        object.append(section, &types, 4);
    }
}
