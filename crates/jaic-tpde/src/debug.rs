//! DWARF for TPDE builds: `jaic-dwarf` describes each function from where TPDE placed its code
//! and the code of each source location, and the sections go into TPDE's object. The locations
//! are the function's [`Op::Loc`](tpde_sys::jai::Op::Loc)s.
//!
//! Line tables and function ranges only: variables need TPDE's frame offsets of the IR's slots,
//! which neither compiler reports yet.
use jaic::abi::Arch;
use jaic::ir::Program;
use jaic_dwarf::{FuncDebug, SrcLoc, Symbol};
use tpde_sys::jai::{self, Compiled, Module};
use tpde_sys::{DebugReloc, DebugSection, RelocTarget};

use super::R;

/// A compiled function to describe.
pub(crate) struct Placed {
    /// Index into `Program::funcs`.
    pub index: usize,
    /// Its symbol, as the relocations to it name it ([`RelocTarget::Symbol`]).
    pub symbol: Symbol<u32>,
    pub name: String,
    pub size: u32,
    pub locs: Vec<SrcLoc>,
    /// Where the code of a `locs` entry starts, as an offset from the function's start, in
    /// address order.
    pub starts: Vec<(u32, u32)>,
}

/// The debug sections of `funcs`, compiled for `arch`.
///
/// # Errors
/// When `jaic-dwarf` cannot describe a function.
pub(crate) fn sections(
    program: &Program,
    arch: Arch,
    funcs: Vec<Placed>,
) -> Result<Vec<DebugSection>, String> {
    let funcs: Vec<(Symbol<u32>, FuncDebug)> = funcs
        .into_iter()
        .map(|f| {
            // Each start runs to the next one, or to the end of the function.
            let ranges = f
                .starts
                .iter()
                .enumerate()
                .filter_map(|(i, &(start, loc))| {
                    let end = f.starts.get(i + 1).map_or(f.size, |&(next, _)| next);

                    (start < end).then_some((start, end, loc))
                })
                .collect();

            (
                f.symbol,
                FuncDebug {
                    index: f.index,
                    name: f.name,
                    first_line: program.funcs[f.index]
                        .as_ref()
                        .and_then(jaic_dwarf::first_line),
                    locs: f.locs,
                    ranges,
                    vars: Vec::new(),
                    size: f.size,
                    frame_size: 0,
                    frame_local: None,
                },
            )
        })
        .collect();
    let encoded = jaic_dwarf::describe(program, arch, "jaic (TPDE)", &funcs, &[])?;
    let position = |id: jaic_dwarf::SectionId| {
        encoded
            .sections
            .iter()
            .position(|(have, ..)| *have == id)
            .map(|i| i as u32)
    };

    encoded
        .sections
        .iter()
        .map(|(id, bytes, relocs)| {
            let relocs = relocs
                .iter()
                .map(|r| {
                    let target = match r.target {
                        jaic_dwarf::RelocationTarget::Symbol(i) => {
                            RelocTarget::Symbol(encoded.symbols[i])
                        }
                        jaic_dwarf::RelocationTarget::Section(to) => {
                            RelocTarget::Section(position(to).ok_or_else(|| {
                                format!("debug information refers to an empty {}", to.name())
                            })?)
                        }
                    };

                    Ok(DebugReloc {
                        offset: r.offset as u64,
                        size: r.size,
                        target,
                        addend: r.addend,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;

            Ok(DebugSection {
                name: id.name(),
                bytes: bytes.clone(),
                relocs,
            })
        })
        .collect()
}

/// A lowered `tpde` function that has debug information.
pub(crate) struct Lowered {
    /// Index into `Program::funcs`.
    pub(crate) index: usize,
    /// Index into [`Module::funcs`].
    pub(crate) flat: usize,
    pub(crate) locs: Vec<SrcLoc>,
}

/// The debug sections of the `tpde` functions `funcs`, compiled as `compiled`.
pub(crate) fn direct_sections(
    program: &Program,
    module: &Module,
    compiled: &Compiled,
    funcs: Vec<Lowered>,
) -> R<Vec<DebugSection>> {
    let mut lines: Vec<Vec<(u64, u32)>> = vec![Vec::new(); module.funcs.len()];

    for line in &compiled.lines {
        lines[line.func as usize].push((line.offset, line.loc));
    }

    let placed = funcs
        .into_iter()
        .map(|f| {
            let sym = module.funcs[f.flat].sym;
            let range = compiled.ranges[f.flat];
            let mut at = std::mem::take(&mut lines[f.flat]);

            at.sort_by_key(|&(offset, _)| offset);

            let (start, len) = module.syms[sym as usize].name;

            Placed {
                index: f.index,
                symbol: Symbol {
                    symbol: sym,
                    // A split program's internal functions are global but hidden.
                    external: module.syms[sym as usize].flags & (jai::SYM_GLOBAL | jai::SYM_HIDDEN)
                        == jai::SYM_GLOBAL,
                },
                name: String::from_utf8_lossy(
                    &module.names[start as usize..(start + len) as usize],
                )
                .into_owned(),
                size: range.size as u32,
                locs: f.locs,
                starts: at
                    .into_iter()
                    .map(|(offset, loc)| ((offset - range.offset) as u32, loc))
                    .collect(),
            }
        })
        .collect();

    Ok(sections(program, Arch::X86_64, placed)?)
}
