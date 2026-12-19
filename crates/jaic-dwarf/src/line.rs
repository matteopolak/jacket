//! The line number program of one compile unit (DWARF 4, section 6.2): the header with its
//! directory and file tables, and a program of one sequence per function.
#![allow(
    clippy::disallowed_methods,
    reason = "DWARF sections are little-endian by what this crate writes (every target here is), whatever the host"
)]
use crate::consts::{
    DW_LNE_END_SEQUENCE, DW_LNE_SET_ADDRESS, DW_LNS_ADVANCE_LINE, DW_LNS_ADVANCE_PC,
    DW_LNS_CONST_ADD_PC, DW_LNS_COPY, DW_LNS_SET_COLUMN, DW_LNS_SET_FILE, DW_LNS_SET_PROLOGUE_END,
};
use crate::die::{sleb, uleb};
use crate::{Relocation, RelocationTarget};

const LINE_BASE: i64 = -5;
const LINE_RANGE: i64 = 14;
const OPCODE_BASE: i64 = 13;
/// The number of operands of each standard opcode, from `DW_LNS_copy`.
const OPERANDS: [u8; 12] = [0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1];

/// One row of the table, as the registers it sets.
#[derive(Clone, Copy)]
pub(crate) struct Row {
    pub(crate) offset: u64,
    pub(crate) file: u32,
    pub(crate) line: u64,
    pub(crate) column: u64,
    pub(crate) prologue_end: bool,
}

/// The program of a unit.
pub(crate) struct Lines {
    comp_dir: String,
    dirs: Vec<String>,
    /// (name, directory number), where directory 0 is the compilation directory.
    files: Vec<(String, u32)>,
    program: Vec<u8>,
    relocs: Vec<Relocation>,
    address_size: u8,
    // The registers of the machine after the last row.
    offset: u64,
    file: u32,
    line: u64,
    column: u64,
}

impl Lines {
    /// A program for a unit compiled in `comp_dir`, whose first file is `file`.
    pub(crate) fn new(comp_dir: &str, file: &str, address_size: u8) -> Self {
        let lines = Lines {
            comp_dir: comp_dir.to_string(),
            dirs: Vec::new(),
            files: Vec::new(),
            program: Vec::new(),
            relocs: Vec::new(),
            address_size,
            offset: 0,
            file: 1,
            line: 1,
            column: 0,
        };

        let _ = file;

        lines
    }

    /// The number of directory `dir`; 0 for the compilation directory.
    pub(crate) fn add_directory(&mut self, dir: &str) -> u32 {
        if dir == self.comp_dir {
            return 0;
        }

        if let Some(i) = self.dirs.iter().position(|d| d == dir) {
            return i as u32 + 1;
        }

        self.dirs.push(dir.to_string());
        self.dirs.len() as u32
    }

    /// The number of file `name` in directory `dir` as the attributes and rows name it.
    pub(crate) fn add_file(&mut self, name: &str, dir: u32) -> u32 {
        if let Some(i) = self.files.iter().position(|f| f.0 == name && f.1 == dir) {
            return i as u32 + 1;
        }

        self.files.push((name.to_string(), dir));
        self.files.len() as u32
    }

    /// Starts the sequence of a function whose code begins at symbol `sym` plus `addend`.
    pub(crate) fn begin_sequence(&mut self, sym: u32, addend: i64) {
        self.program.push(0);
        uleb(&mut self.program, 1 + u64::from(self.address_size));
        self.program.push(DW_LNE_SET_ADDRESS);
        self.relocs.push(Relocation {
            offset: self.program.len(),
            size: self.address_size,
            target: RelocationTarget::Symbol(sym as usize),
            addend,
        });
        self.program
            .extend(std::iter::repeat_n(0, usize::from(self.address_size)));
        self.offset = 0;
        self.file = 1;
        self.line = 1;
        self.column = 0;
    }

    /// Appends `row` to the table.
    pub(crate) fn row(&mut self, row: Row) {
        let p = &mut self.program;

        if row.prologue_end {
            p.push(DW_LNS_SET_PROLOGUE_END);
        }

        if row.file != self.file {
            p.push(DW_LNS_SET_FILE);
            uleb(p, u64::from(row.file));
            self.file = row.file;
        }

        if row.column != self.column {
            p.push(DW_LNS_SET_COLUMN);
            uleb(p, row.column);
            self.column = row.column;
        }

        let line = row.line as i64 - self.line as i64;
        let address = row.offset - self.offset;

        self.advance(line, address);
        self.line = row.line;
        self.offset = row.offset;
    }

    /// Advances by `line` lines and `address` bytes and appends a row.
    fn advance(&mut self, line: i64, address: u64) {
        let p = &mut self.program;
        let mut line = line;

        // A line step special opcodes cannot make is made first, by itself.
        if !(LINE_BASE..LINE_BASE + LINE_RANGE).contains(&line) {
            p.push(DW_LNS_ADVANCE_LINE);
            sleb(p, line);
            line = 0;
        }

        if line == 0 && address == 0 {
            p.push(DW_LNS_COPY);
            return;
        }

        let special = |address: u64| {
            let opcode = (line - LINE_BASE) + LINE_RANGE * address as i64 + OPCODE_BASE;

            (opcode <= 255).then_some(opcode as u8)
        };

        if let Some(opcode) = special(address) {
            p.push(opcode);
            return;
        }

        // The address advance of `DW_LNS_const_add_pc` is that of special opcode 255.
        let const_add = ((255 - OPCODE_BASE) / LINE_RANGE) as u64;

        if address >= const_add
            && let Some(opcode) = special(address - const_add)
        {
            p.push(DW_LNS_CONST_ADD_PC);
            // With nothing left to advance the row is made by `DW_LNS_copy`.
            p.push(if line == 0 && address == const_add {
                DW_LNS_COPY
            } else {
                opcode
            });

            return;
        }

        p.push(DW_LNS_ADVANCE_PC);
        uleb(p, address);

        match special(0).filter(|_| line != 0) {
            Some(opcode) => p.push(opcode),
            None => p.push(DW_LNS_COPY),
        }
    }

    /// Ends the sequence at `end` bytes from its start.
    pub(crate) fn end_sequence(&mut self, end: u64) {
        let p = &mut self.program;

        if end != self.offset {
            p.push(DW_LNS_ADVANCE_PC);
            uleb(p, end - self.offset);
        }

        p.extend_from_slice(&[0, 1, DW_LNE_END_SEQUENCE]);
    }

    /// The section: header and program, and the relocations of the addresses in it.
    pub(crate) fn finish(self) -> (Vec<u8>, Vec<Relocation>) {
        let mut header = vec![
            1,
            1,
            1,
            LINE_BASE as u8,
            LINE_RANGE as u8,
            OPCODE_BASE as u8,
        ];

        header.extend_from_slice(&OPERANDS);

        for dir in &self.dirs {
            header.extend_from_slice(dir.as_bytes());
            header.push(0);
        }

        header.push(0);

        for (name, dir) in &self.files {
            header.extend_from_slice(name.as_bytes());
            header.push(0);
            uleb(&mut header, u64::from(*dir));
            uleb(&mut header, 0);
            uleb(&mut header, 0);
        }

        header.push(0);

        let mut out = Vec::with_capacity(10 + header.len() + self.program.len());
        let length = 2 + 4 + header.len() + self.program.len();

        out.extend_from_slice(&(length as u32).to_le_bytes());
        out.extend_from_slice(&4_u16.to_le_bytes());
        out.extend_from_slice(&(header.len() as u32).to_le_bytes());
        out.extend_from_slice(&header);
        let base = out.len();

        out.extend_from_slice(&self.program);

        let relocs = self
            .relocs
            .into_iter()
            .map(|mut r| {
                r.offset += base;
                r
            })
            .collect();

        (out, relocs)
    }
}
