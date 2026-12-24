//! DWARF writer over `jaic-dwarf` (part D1): a `DebugWriter` for ELF, Mach-O and wasm.
//!
//! The functions are collected as they are compiled; `finish` has `jaic_dwarf::describe` turn them
//! into sections and installs each one, with its relocations, into the object as
//! `SectionKind::Dwarf`. What a relocation becomes depends on the format:
//!
//! - ELF and COFF: `Abs32`/`Abs64` against the symbol, or against the debug section.
//! - Mach-O: the same against symbols (the object writer puts the address in place, as `dsymutil`
//!   and lldb read it); a value that points into another debug section is final, so it is written
//!   into the bytes and has no relocation.
//! - wasm: `WasmFuncOffsetI32` (wasm32, 4-byte addresses) or `WasmFuncOffsetI64` (wasm64) for
//!   code, `WasmMemAddrI32` or `I64` for data, and `WasmSectionOffsetI32` between debug
//!   sections. A function's frame base is the local its record names.
use jaic::abi::Arch;
use jaic::ir::{GlobalId, Program};
use jaic::target::Target;
use jaic_dwarf::{Encoded, FuncDebug, RelocationTarget as From, SectionId as Dwarf, Symbol};
use jaic_object::{Format, ObjectSink, RelocKind, RelocTarget, SectionId, SectionKind, SymId};

use super::DebugWriter;
use crate::Error;

/// Writes DWARF for `arch`.
pub struct DwarfWriter {
    arch: Arch,
    /// Bytes in an address: 4 on wasm32, 8 elsewhere.
    address_size: u8,
    producer: String,
    funcs: Vec<(Symbol<SymId>, FuncDebug)>,
}

impl DwarfWriter {
    /// A writer for code of `arch`; `producer` is the compile unit's `DW_AT_producer`.
    #[must_use]
    pub fn new(arch: Arch, producer: &str) -> Self {
        DwarfWriter {
            arch,
            address_size: 8,
            producer: producer.into(),
            funcs: Vec::new(),
        }
    }
}

/// The DWARF writer for `target`, or why there is none.
///
/// # Errors
/// [`Error::Unsupported`] for a target with no calling-convention family.
pub fn writer_for(target: Target, producer: &str) -> Result<Box<dyn DebugWriter>, Error> {
    let Some(arch) = target.arch() else {
        return Err(Error::Unsupported {
            rule: crate::check::Rule::Target,
            what: "debug information for this target".into(),
            place: None,
        });
    };

    let mut writer = DwarfWriter::new(arch, producer);

    if target.cpu == jaic::target::TargetCpu::Wasm && target.memory32 {
        writer.address_size = 4;
    }

    Ok(Box::new(writer))
}

impl DebugWriter for DwarfWriter {
    fn function(&mut self, sym: SymId, external: bool, record: FuncDebug) {
        self.funcs.push((
            Symbol {
                symbol: sym,
                external,
            },
            record,
        ));
    }

    fn finish(
        self: Box<Self>,
        program: &Program,
        globals: &dyn Fn(GlobalId) -> Option<(SymId, bool)>,
        object: &mut dyn ObjectSink<'_>,
    ) -> Result<(), String> {
        // `globals` may be freed by now, so the table is as long as the ids the debug records name.
        let count = program
            .debug_globals
            .iter()
            .map(|g| g.global.0 as usize + 1)
            .max()
            .unwrap_or(0);
        let table: Vec<Option<Symbol<SymId>>> = (0..count as u32)
            .map(|i| {
                globals(GlobalId(i)).map(|(symbol, external)| Symbol {
                    symbol,
                    external,
                })
            })
            .collect();
        let encoded = jaic_dwarf::describe_sized(
            program,
            self.arch,
            self.address_size,
            &self.producer,
            &self.funcs,
            &table,
        )?;
        let code: Vec<SymId> = self.funcs.iter().map(|(f, _)| f.symbol).collect();

        drop(self.funcs);
        install(encoded, &code, object)
    }
}

/// The name of a DWARF section as `SectionKind::Dwarf` wants it: without `.debug_`.
fn short_name(id: Dwarf) -> Result<&'static str, String> {
    id.name()
        .strip_prefix(".debug_")
        .ok_or_else(|| format!("debug information has a `{}` section", id.name()))
}

/// Writes the sections of `encoded` into `object`; `code` are the symbols that name functions.
fn install(
    encoded: Encoded<SymId>,
    code: &[SymId],
    object: &mut dyn ObjectSink<'_>,
) -> Result<(), String> {
    let format = object.spec().format;
    let mut ids: Vec<(Dwarf, SectionId)> = Vec::new();

    for (id, ..) in &encoded.sections {
        ids.push((*id, object.section(SectionKind::Dwarf(short_name(*id)?), 1)));
    }

    let symbols = encoded.symbols;

    for ((id, mut data, relocs), &(_, section)) in encoded.sections.into_iter().zip(&ids) {
        let mut pending = Vec::with_capacity(relocs.len());

        for r in relocs {
            let at = r.offset;
            let size = r.size;

            match r.target {
                From::Section(to) => {
                    let Some(&(_, target)) = ids.iter().find(|(have, _)| *have == to) else {
                        return Err(format!(
                            "debug information refers to an empty {}",
                            to.name()
                        ));
                    };

                    match format {
                        Format::MachO => put(&mut data, at, size, r.addend as u64)?,
                        Format::Wasm => {
                            check_size(size, 4, "a section offset")?;
                            pending.push(reloc(
                                at,
                                RelocKind::WasmSectionOffsetI32,
                                RelocTarget::Section(target),
                                r.addend,
                            ));
                        }
                        // An offset from the section's start, not an address: a PE image's
                        // addresses do not fit the field.
                        Format::Coff if size == 4 => pending.push(reloc(
                            at,
                            RelocKind::CoffSecRel32,
                            RelocTarget::Section(target),
                            r.addend,
                        )),
                        _ => pending.push(reloc(
                            at,
                            absolute(size)?,
                            RelocTarget::Section(target),
                            r.addend,
                        )),
                    }
                }
                From::Symbol(i) => {
                    let sym = symbols[i];
                    let kind = if format == Format::Wasm {
                        wasm_address(size, code.contains(&sym))?
                    } else {
                        absolute(size)?
                    };

                    pending.push(reloc(at, kind, RelocTarget::Sym(sym), r.addend));
                }
            }
        }

        let piece = jaic_object::Piece {
            bytes: data,
            zeros: 0,
            defs: Vec::new(),
            relocs: pending,
        };

        object.append_piece(section, piece, 1);

        let _ = id;
    }

    Ok(())
}

/// A relocation of a debug section's piece.
fn reloc(at: usize, kind: RelocKind, target: RelocTarget, addend: i64) -> jaic_object::PieceReloc {
    jaic_object::PieceReloc {
        at: at as u64,
        kind,
        target,
        addend,
    }
}

/// The absolute relocation of a field of `size` bytes.
fn absolute(size: u8) -> Result<RelocKind, String> {
    match size {
        4 => Ok(RelocKind::Abs32),
        8 => Ok(RelocKind::Abs64),
        _ => Err(format!("debug information has a {size}-byte address")),
    }
}

/// The wasm relocation for the address of code (`is_code`) or data in a field of `size` bytes.
fn wasm_address(size: u8, is_code: bool) -> Result<RelocKind, String> {
    match (size, is_code) {
        (4, true) => Ok(RelocKind::WasmFuncOffsetI32),
        (4, false) => Ok(RelocKind::WasmMemAddrI32),
        (8, false) => Ok(RelocKind::WasmMemAddrI64),
        (8, true) => Ok(RelocKind::WasmFuncOffsetI64),
        _ => Err(format!("debug information has a {size}-byte address")),
    }
}

/// Fails unless `size` is `want`.
fn check_size(size: u8, want: u8, what: &str) -> Result<(), String> {
    if size == want {
        Ok(())
    } else {
        Err(format!("{what} of {size} bytes is not {want}"))
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "the DWARF sections of every target here are little-endian, whatever the host"
)]
/// Stores `value` little-endian in the `size` bytes at `at`.
fn put(data: &mut [u8], at: usize, size: u8, value: u64) -> Result<(), String> {
    let field = data
        .get_mut(at..at + usize::from(size))
        .ok_or("a debug relocation lies outside its section")?;

    field.copy_from_slice(&value.to_le_bytes()[..field.len()]);
    Ok(())
}
