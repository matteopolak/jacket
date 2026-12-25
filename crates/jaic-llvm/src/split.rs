//! Parallel machine-code generation for optimized builds.
//!
//! The optimizer needs the whole program in one module (to inline across it), but after it
//! has run, instruction selection and register allocation work one function at a time. So
//! the optimized module is written to bitcode once, each worker thread reads it into its own
//! LLVM context, keeps the bodies of its share of the functions (and, in unit 0, the global
//! data), turns everything else into declarations, and writes its own object file.
//!
//! Local symbols must be visible across those objects, so before splitting every internal or
//! private definition becomes a hidden external one, under a name
//! no other output has (`lower::output_suffix`): two static libraries that hold the same procedure
//! can be linked into one program. The linked
//! executable exports the same symbols as before; only the objects differ.

use std::path::{Path, PathBuf};

use inkwell::context::Context;
use inkwell::memory_buffer::MemoryBuffer;
use inkwell::module::Module;
use inkwell::targets::{FileType, TargetMachine};
use jaic::fxhash::HashMap;

use crate::llvm_c::modules::{
    self, calls_fiber_routines, expose_locals, functions, globals, is_definition, module_asm, name,
    set_module_asm, strip_body, weight,
};

/// LLVM instructions per codegen unit below which another thread does not pay for itself
/// (each unit re-reads the whole module's bitcode). Splitting changes the code not at all, so
/// the size is set by compile time alone. Machine code for an optimized 13,000-instruction
/// module (a program that prints) took 127 ms in one piece; in 2, 3, 4, 6, 8, 10 units the
/// whole build took 238, 224, 220, 228, 230, 236 ms against 291 ms for one, so a unit of about
/// 3,500 is the best size and more units only add the cost of reading the module again.
const INSTS_PER_UNIT: usize = 3_500;

/// Each unit after the first holds its own copy of the module's declarations and debug
/// information, so more units cost memory for little gain once the optimizer (which stays
/// serial) dominates.
const MAX_UNITS: usize = 8;

/// How many units to split the optimized `module` into (1: don't). The module's size alone decides,
/// not the number of threads: the linker lays the same objects out the same way on every machine.
pub(crate) fn units_for(module: &Module, forced: Option<usize>) -> usize {
    // Tests force a split of programs far below the threshold.
    if let Some(n) = forced {
        return n.max(1);
    }

    let insts: usize = functions(module.as_mut_ptr()).into_iter().map(weight).sum();
    (insts / INSTS_PER_UNIT).clamp(1, MAX_UNITS)
}

/// Write the optimized `module` as `units` object files, `path`, then `path.1.o`..., in
/// parallel. `machine` makes a target machine for each unit. `fibers` is the target's fiber
/// assembly (`jaic::fiber::module_asm`): its symbols are local to an object file, so every unit
/// that calls the routines gets its own copy. `suffix` ends the names that were local to the module.
pub(crate) fn emit(
    module: &Module,
    units: usize,
    path: &Path,
    coff: bool,
    fibers: Option<&str>,
    suffix: &str,
    machine: &(dyn Fn() -> Result<TargetMachine, String> + Sync),
) -> Result<Vec<PathBuf>, String> {
    let m = module.as_mut_ptr();

    // COFF has no hidden visibility; on MinGW, LLVM turns it into `-exclude-symbols:` linker
    // directives with the names unquoted, which breaks on names with spaces or commas.
    expose_locals(m, !coff, suffix);
    // Largest functions first, each to the lightest unit. Unit 0 also holds the data.
    let mut defs: Vec<(String, usize)> = functions(m)
        .into_iter()
        .filter(|&f| is_definition(f))
        .map(|f| (name(f), weight(f)))
        .collect();

    defs.sort_by_key(|d| std::cmp::Reverse(d.1));
    let mut load = vec![0usize; units];

    load[0] = globals(m).len() / 4;
    let mut owner: HashMap<String, usize> = HashMap::default();

    for (name, w) in defs {
        let unit = (0..units).min_by_key(|&u| load[u]).unwrap_or(0);

        load[unit] += w;
        owner.insert(name, unit);
    }

    // The program's module assembly (a board's reset code) is unit 0's alone, and stays out of
    // the bitcode the other units read: writing bitcode parses it for its symbols with the
    // target's baseline CPU, which rejects instructions of a CPU feature (AVR's `lpm r0, Z+`).
    let asm = module_asm(m);

    set_module_asm(m, b"");
    let bitcode = module.write_bitcode_to_memory().as_slice().to_vec();

    set_module_asm(m, &asm);
    let paths: Vec<PathBuf> = (0..units)
        .map(|u| {
            if u == 0 {
                return path.to_path_buf();
            }

            let mut name = path.to_path_buf().into_os_string();

            name.push(format!(".{u}.o"));
            PathBuf::from(name)
        })
        .collect();
    let reading = std::sync::Mutex::new(());
    let mut first = Ok(());
    let rest = jaic::pool::units(
        units - 1,
        |index| {
            let u = index + 1;
            let context = Context::create();
            // One unit at a time holds a whole copy of the module; each drops what
            // it does not own before the next reads, so memory grows by about one
            // module rather than one per unit.
            let module = {
                let _turn = reading
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let buffer = MemoryBuffer::create_from_memory_range_copy(&bitcode, "jai");
                let module = Module::parse_bitcode_from_buffer(&buffer, &context)
                    .map_err(|e| e.to_string())?;

                keep_unit(&module, &owner, u);

                if let Some(text) = fibers
                    && calls_fiber_routines(module.as_mut_ptr())
                {
                    set_module_asm(module.as_mut_ptr(), text.as_bytes());
                }

                module
            };

            write(&module, machine, &paths[u])
        },
        || {
            // Unit 0 is the original module, cut down in place; it stays on this thread.
            keep_unit(module, &owner, 0);
            first = write(module, machine, path);
        },
    );

    rest.into_iter()
        .chain([first])
        .collect::<Result<Vec<()>, String>>()?;
    Ok(paths)
}

fn write(
    module: &Module,
    machine: &(dyn Fn() -> Result<TargetMachine, String> + Sync),
    path: &Path,
) -> Result<(), String> {
    machine()?
        .write_to_file(module, FileType::Object, path)
        .map_err(|e| e.to_string())
}

/// Reduce `module` to unit `unit`: other units' functions become declarations, and outside
/// unit 0 so does the data.
fn keep_unit(module: &Module, owner: &HashMap<String, usize>, unit: usize) {
    let m = module.as_mut_ptr();

    for f in functions(m) {
        if is_definition(f) && owner.get(&name(f)).copied().unwrap_or(0) != unit {
            strip_body(f);
        }
    }

    if unit == 0 {
        return;
    }

    for g in globals(m) {
        modules::strip_unit_global(g);
    }
}
