//! Unwind tables: `.eh_frame` for Linux objects, the call frame information glibc's
//! `backtrace` and the unwinders read to walk the stack, and `.pdata`/`.xdata` for Windows ones,
//! which `RtlVirtualUnwind`, `StackWalk64` and structured exception handling read (macOS's
//! `backtrace` follows frame pointers instead).
//!
//! Cranelift reports each function's unwind information; this module writes it as sections
//! whose entries point at the functions by relocation.
use cranelift_codegen::isa::TargetIsa;
use cranelift_codegen::isa::unwind::UnwindInfo;
use gimli::RunTimeEndian;
use gimli::constants::{DW_EH_PE_pcrel, DW_EH_PE_sdata4};
use gimli::write::{Address, EhFrame, EndianVec, FrameTable, RelocationTarget};
use object::write::{Object, Relocation as ObjReloc, SymbolId, SymbolSection};
use object::{RelocationEncoding, RelocationFlags, RelocationKind, SectionKind};

use super::R;
use super::debuginfo::SectionWriter;

/// One function's unwind information.
pub(crate) struct Frame {
    pub(crate) symbol: SymbolId,
    /// The function's code size in bytes.
    pub(crate) size: u32,
    pub(crate) info: UnwindInfo,
}

/// Add the unwind sections covering `frames`: `.eh_frame` for System V information, `.pdata` and
/// `.xdata` for Windows x64 information.
pub(crate) fn emit(object: &mut Object<'static>, isa: &dyn TargetIsa, frames: &[Frame]) -> R<()> {
    let mut systemv = Vec::new();
    let mut windows = Vec::new();

    for f in frames {
        match &f.info {
            UnwindInfo::SystemV(info) => systemv.push((f.symbol, info)),
            UnwindInfo::WindowsX64(info) => windows.push((f.symbol, f.size, info)),
            _ => return Err("unwind information of an unexpected kind".into()),
        }
    }

    eh_frame(object, isa, &systemv)?;
    pdata(object, &windows)
}

/// `.xdata` holds each function's `UNWIND_INFO`, 4-byte aligned; `.pdata` one `RUNTIME_FUNCTION`
/// per function (start, end and unwind information, each an image-relative address), in code
/// order, as the loader's binary search needs. The linker sorts entries of different objects.
fn pdata(
    object: &mut Object<'static>,
    frames: &[(
        SymbolId,
        u32,
        &cranelift_codegen::isa::unwind::winx64::UnwindInfo,
    )],
) -> R<()> {
    use object::pe::IMAGE_REL_AMD64_ADDR32NB;

    if frames.is_empty() {
        return Ok(());
    }

    let mut xdata = Vec::new();
    let mut offsets = Vec::with_capacity(frames.len());

    for (_, _, info) in frames {
        let at = xdata.len();

        xdata.resize(at + info.emit_size(), 0);
        info.emit(&mut xdata[at..]);
        offsets.push(at as u32);
    }

    let xsection = object.add_section(Vec::new(), b".xdata".to_vec(), SectionKind::ReadOnlyData);

    object.set_section_data(xsection, xdata, 4);
    let xsymbol = object.section_symbol(xsection);
    let psection = object.add_section(Vec::new(), b".pdata".to_vec(), SectionKind::ReadOnlyData);
    let mut pdata = Vec::with_capacity(12 * frames.len());
    let mut relocs: Vec<(u64, SymbolId, i64)> = Vec::with_capacity(3 * frames.len());

    for (k, &(symbol, size, _)) in frames.iter().enumerate() {
        let at = pdata.len() as u64;

        pdata.extend_from_slice(&[0; 12]);
        relocs.push((at, symbol, 0));
        relocs.push((at + 4, symbol, i64::from(size)));
        relocs.push((at + 8, xsymbol, i64::from(offsets[k])));
    }

    object.set_section_data(psection, pdata, 4);

    for (offset, symbol, addend) in relocs {
        object
            .add_relocation(
                psection,
                ObjReloc {
                    offset,
                    symbol,
                    addend,
                    flags: RelocationFlags::Coff {
                        typ: IMAGE_REL_AMD64_ADDR32NB,
                    },
                },
            )
            .map_err(|e| format!("could not write unwind information: {e}"))?;
    }

    Ok(())
}

/// The `.eh_frame` section covering `frames`, each a function's symbol and its System V unwind
/// information.
fn eh_frame(
    object: &mut Object<'static>,
    isa: &dyn TargetIsa,
    frames: &[(
        SymbolId,
        &cranelift_codegen::isa::unwind::systemv::UnwindInfo,
    )],
) -> R<()> {
    if frames.is_empty() {
        return Ok(());
    }

    let mut cie = isa
        .create_systemv_cie()
        .ok_or("no common information entry for unwinding")?;

    // Function addresses relative to the entry, as position-independent executables need: an
    // absolute one is a relocation in a read-only section.
    cie.fde_address_encoding = DW_EH_PE_pcrel | DW_EH_PE_sdata4;
    let mut table = FrameTable::default();
    let cie = table.add_cie(cie);

    for (i, (_, info)) in frames.iter().enumerate() {
        table.add_fde(
            cie,
            info.to_fde(Address::Symbol {
                symbol: i,
                addend: 0,
            }),
        );
    }

    let mut eh = EhFrame(SectionWriter {
        data: EndianVec::new(RunTimeEndian::Little),
        relocs: Vec::new(),
    });

    table
        .write_eh_frame(&mut eh)
        .map_err(|e| format!("could not write unwind information: {e}"))?;
    let SectionWriter {
        data,
        relocs,
    } = eh.0;
    let section = object.add_section(Vec::new(), b".eh_frame".to_vec(), SectionKind::ReadOnlyData);

    object.set_section_data(section, data.into_vec(), 8);

    // Each function through its section's symbol: a pc-relative reference to an exported procedure
    // itself is one a linker refuses in a shared object, where that symbol can be preempted.
    let anchors: Vec<(SymbolId, i64)> = frames
        .iter()
        .map(|&(symbol, _)| {
            let (section, value) = {
                let defined = object.symbol(symbol);

                (defined.section, defined.value)
            };

            match section {
                SymbolSection::Section(function_section) => (
                    object.section_symbol(function_section),
                    i64::try_from(value).unwrap_or(0),
                ),
                _ => (symbol, 0),
            }
        })
        .collect();

    for r in relocs {
        let RelocationTarget::Symbol(i) = r.target else {
            continue;
        };
        let relative = r.eh_pe.is_some_and(|pe| pe.application() == DW_EH_PE_pcrel);

        object
            .add_relocation(
                section,
                ObjReloc {
                    offset: r.offset as u64,
                    symbol: anchors[i].0,
                    addend: r.addend + anchors[i].1,
                    flags: RelocationFlags::Generic {
                        kind: if relative {
                            RelocationKind::Relative
                        } else {
                            RelocationKind::Absolute
                        },
                        encoding: RelocationEncoding::Generic,
                        size: r.size * 8,
                    },
                },
            )
            .map_err(|e| format!("could not write unwind information: {e}"))?;
    }

    Ok(())
}
