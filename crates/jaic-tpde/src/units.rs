//! Splitting a program into codegen units that compile on separate threads.
//!
//! Each unit is its own module and object file, so the functions of one unit that another uses,
//! and the data unit 0 defines that another uses, are symbols across objects: those internal
//! symbols are global with hidden visibility, which the linked executable does not export. The
//! rest stay local, which keeps the linker's work what it is for one object.
use std::path::{Path, PathBuf};

use jaic::ir::{Callee, Func, Inst, Program, RelocTarget};
use jaic_native::Options;

/// IR instructions per unit below which another thread does not pay for its own module and
/// object. Each unit declares every symbol of the program and adds an object to the link, which
/// costs about as much as compiling a few thousand instructions.
const INSTS_PER_UNIT: usize = 10_000;

/// Units per thread at most: a few more than threads evens out units that finish at different
/// times.
const UNITS_PER_THREAD: usize = 2;

/// How the program's functions are shared among units.
pub(crate) struct Plan {
    /// The unit of each `Program::funcs` entry (unused for empty entries).
    pub(crate) owner: Vec<u32>,
    pub(crate) units: u32,
    /// Per function: another unit uses it.
    pub(crate) shared_funcs: Vec<bool>,
    /// Per global: a unit other than 0 uses it.
    pub(crate) shared_globals: Vec<bool>,
}

impl Plan {
    /// Which functions and globals are used outside the unit that defines them.
    fn find_shared(&mut self, program: &Program) {
        self.shared_funcs = vec![false; program.funcs.len()];
        self.shared_globals = vec![false; program.globals.len()];

        if self.units == 1 {
            return;
        }

        // Every unit reports failed checks through the program's reporter.
        if let Some(id) = program.check_failed {
            self.shared_funcs[id.0 as usize] = true;
        }

        // `legalize_func` calls these from any unit, though no instruction names them yet.
        for id in program.soft_float_routines.values() {
            self.shared_funcs[id.0 as usize] = true;
        }

        for (i, func) in program.funcs.iter().enumerate() {
            let Some(func) = func else {
                continue;
            };
            let unit = self.owner[i];

            for inst in func.blocks.iter().flat_map(|b| &b.insts) {
                match inst {
                    Inst::Call(call) => {
                        if let Callee::Func(id) = call.callee
                            && self.owner[id.0 as usize] != unit
                        {
                            self.shared_funcs[id.0 as usize] = true;
                        }
                    }
                    Inst::FuncAddr {
                        func: id, ..
                    } if self.owner[id.0 as usize] != unit => {
                        self.shared_funcs[id.0 as usize] = true;
                    }
                    Inst::GlobalAddr {
                        global, ..
                    } if unit != 0 => self.shared_globals[global.0 as usize] = true,
                    _ => {}
                }
            }
        }

        // The data is in unit 0.
        for reloc in program.globals.iter().flat_map(|g| &g.relocs) {
            if let RelocTarget::Func(id) = reloc.target
                && self.owner[id.0 as usize] != 0
            {
                self.shared_funcs[id.0 as usize] = true;
            }
        }
    }
}

/// A function's size, as the work it is to compile.
fn weight(func: &Func) -> usize {
    func.blocks.iter().map(|b| b.insts.len() + 1).sum()
}

/// How many units to compile `program` in: `-codegen_units` when set, one for `-no_split` or
/// `enable_split_modules = false`, otherwise one per [`INSTS_PER_UNIT`] instructions, at most
/// [`UNITS_PER_THREAD`] per thread.
fn count(program: &Program, options: &Options, insts: usize) -> usize {
    let codegen = &options.codegen;

    if codegen.single_unit || codegen.split_modules == Some(false) {
        return 1;
    }

    if let Some(n) = codegen.units {
        return n.max(1);
    }

    let threads = jaic::pool::threads();

    if threads == 1 {
        return 1;
    }

    (insts / INSTS_PER_UNIT)
        .clamp(1, threads * UNITS_PER_THREAD)
        .min(program.funcs.len().max(1))
}

/// Share `program`'s functions among units: the largest first, each to the unit with the least
/// work so far. Unit 0 also defines the data, counted as one instruction per 64 bytes.
pub(crate) fn plan(program: &Program, options: &Options) -> Plan {
    let mut funcs: Vec<(usize, usize)> = program
        .funcs
        .iter()
        .enumerate()
        .filter_map(|(i, f)| f.as_ref().map(|f| (i, weight(f))))
        .collect();
    let units = count(program, options, funcs.iter().map(|&(_, w)| w).sum());
    let mut owner = vec![0; program.funcs.len()];

    if units > 1 {
        let mut load = vec![0usize; units];

        load[0] = program.globals.iter().map(|g| g.init.len() / 64 + 1).sum();
        funcs.sort_by_key(|&(i, w)| (std::cmp::Reverse(w), i));

        for (i, w) in funcs {
            let lightest = (0..units).min_by_key(|&u| (load[u], u)).unwrap_or(0);

            load[lightest] += w;
            owner[i] = lightest as u32;
        }
    }

    let mut plan = Plan {
        owner,
        units: units as u32,
        shared_funcs: Vec::new(),
        shared_globals: Vec::new(),
    };

    plan.find_shared(program);
    plan
}

/// The object unit `unit` writes: `path` for the first, `x.1.o`, `x.2.o`... beside it for the
/// others.
pub(crate) fn path(path: &Path, unit: u32) -> PathBuf {
    if unit == 0 {
        return path.to_path_buf();
    }

    let mut name = path.file_stem().unwrap_or_default().to_os_string();

    name.push(format!(".{unit}"));

    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }

    path.with_file_name(name)
}
