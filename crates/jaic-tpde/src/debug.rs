//! DWARF for `tpde-direct` builds: `jaic-dwarf` describes each function from where TPDE placed
//! it and its [`Op::Loc`](tpde_sys::jai::Op::Loc)s, and the sections go into TPDE's object.
//!
//! Line tables and function ranges only: variables need TPDE's frame offsets of the IR's slots,
//! which the compiler does not report yet.
use jaic::ir::Program;
use jaic_dwarf::{FuncDebug, SrcLoc, Symbol};
use tpde_sys::jai::{self, Compiled, DebugReloc, DebugSection, Module, RelocTarget};

use super::R;

/// A lowered function that has debug information.
pub(crate) struct Lowered {
    /// Index into `Program::funcs`.
    pub(crate) index: usize,
    /// Index into [`Module::funcs`].
    pub(crate) flat: usize,
    pub(crate) locs: Vec<SrcLoc>,
}

/// The debug sections of `funcs`, compiled as `compiled`.
pub(crate) fn sections(
    program: &Program,
    module: &Module,
    compiled: &Compiled,
    funcs: Vec<Lowered>,
) -> R<Vec<DebugSection>> {
    let mut lines: Vec<Vec<(u64, u32)>> = vec![Vec::new(); module.funcs.len()];

    for line in &compiled.lines {
        lines[line.func as usize].push((line.offset, line.loc));
    }

    let funcs: Vec<(Symbol<u32>, FuncDebug)> = funcs
        .into_iter()
        .map(|f| {
            let sym = module.funcs[f.flat].sym;
            let range = compiled.ranges[f.flat];
            let size = range.size as u32;
            let mut at = std::mem::take(&mut lines[f.flat]);

            at.sort_by_key(|&(offset, _)| offset);
            // Each position runs to the next one, or to the end of the function.
            let ranges = at
                .iter()
                .enumerate()
                .filter_map(|(i, &(offset, loc))| {
                    let start = (offset - range.offset) as u32;
                    let end = at
                        .get(i + 1)
                        .map_or(size, |&(next, _)| (next - range.offset) as u32);

                    (start < end).then_some((start, end, loc))
                })
                .collect();
            let (start, len) = module.syms[sym as usize].name;
            let name =
                String::from_utf8_lossy(&module.names[start as usize..(start + len) as usize])
                    .into_owned();
            let symbol = Symbol {
                symbol: sym,
                external: module.syms[sym as usize].flags & jai::SYM_GLOBAL != 0,
            };

            (
                symbol,
                FuncDebug {
                    index: f.index,
                    name,
                    locs: f.locs,
                    ranges,
                    vars: Vec::new(),
                    size,
                    frame_size: 0,
                },
            )
        })
        .collect();
    let encoded =
        jaic_dwarf::describe(program, jaic::abi::Arch::X86_64, "jaic (TPDE)", &funcs, &[])?;
    let position = |id: gimli::SectionId| {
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
                        gimli::write::RelocationTarget::Symbol(i) => {
                            RelocTarget::Symbol(encoded.symbols[i])
                        }
                        gimli::write::RelocationTarget::Section(to) => {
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
                .collect::<R<Vec<_>>>()?;

            Ok(DebugSection {
                name: id.name(),
                bytes: bytes.clone(),
                relocs,
            })
        })
        .collect()
}
