//! `.eh_frame` for Linux objects: the call frame information glibc's `backtrace` and the
//! unwinders read to walk the stack (macOS's `backtrace` follows frame pointers instead).
//!
//! Cranelift reports each function's unwind information; this module writes it as one
//! `.eh_frame` section whose entries point at the functions by relocation.
use cranelift_codegen::isa::TargetIsa;
use cranelift_codegen::isa::unwind::systemv::UnwindInfo;
use gimli::RunTimeEndian;
use gimli::constants::{DW_EH_PE_pcrel, DW_EH_PE_sdata4};
use gimli::write::{Address, EhFrame, EndianVec, FrameTable, RelocationTarget};
use object::write::{Object, Relocation as ObjReloc, SymbolId};
use object::{RelocationEncoding, RelocationFlags, RelocationKind, SectionKind};

use super::R;
use super::debuginfo::SectionWriter;

/// Add the `.eh_frame` section covering `frames`, each a function's symbol and its unwind
/// information.
pub(crate) fn emit(
    object: &mut Object<'static>,
    isa: &dyn TargetIsa,
    frames: &[(SymbolId, UnwindInfo)],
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
                    symbol: frames[i].0,
                    addend: r.addend,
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
