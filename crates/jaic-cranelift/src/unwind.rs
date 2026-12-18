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

/// `info` as bytes [`from_bytes`] reads back, or `None` when this build cannot keep it: only System V
/// information is kept; Windows information is written again by each build.
pub(crate) fn to_bytes(info: &UnwindInfo) -> Option<Vec<u8>> {
    match info {
        UnwindInfo::SystemV(info) => crate::wire::to_bytes(info),
        _ => None,
    }
}

/// The unwind information [`to_bytes`] made, or `None` when `bytes` are not from it.
pub(crate) fn from_bytes(bytes: &[u8]) -> Option<UnwindInfo> {
    crate::wire::from_bytes(bytes).map(UnwindInfo::SystemV)
}

#[cfg(test)]
mod tests {
    use cranelift_codegen::control::ControlPlane;
    use cranelift_codegen::ir::{
        self, InstBuilder, StackSlotData, StackSlotKind, UserFuncName, types,
    };
    use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
    use jaic::target::Target;

    use super::{from_bytes, to_bytes};

    /// The unwind information of a function with a frame and a call, for `target`.
    fn unwind_of(target: &str) -> cranelift_codegen::isa::unwind::UnwindInfo {
        let target = Target::parse(target).unwrap();
        let isa = crate::isa::target_isa(target, &jaic_native::Options::default()).unwrap();
        let mut func = ir::Function::with_name_signature(
            UserFuncName::default(),
            ir::Signature::new(isa.default_call_conv()),
        );
        let mut context = FunctionBuilderContext::new();
        let mut b = FunctionBuilder::new(&mut func, &mut context);
        let callee_sig = b.import_signature(ir::Signature::new(isa.default_call_conv()));
        let name = b.func.declare_imported_user_function(ir::UserExternalName {
            namespace: 0,
            index: 1,
        });
        let callee = b.import_function(ir::ExtFuncData {
            name: ir::ExternalName::user(name),
            signature: callee_sig,
            colocated: false,
            patchable: false,
        });
        let entry = b.create_block();

        b.switch_to_block(entry);
        let slot =
            b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 40, 3));
        let addr = b.ins().stack_addr(types::I64, slot, 0);

        b.ins().store(ir::MemFlagsData::new(), addr, addr, 0);
        b.ins().call(callee, &[]);
        b.ins().return_(&[]);
        b.seal_all_blocks();
        b.finalize(isa.frontend_config());

        let mut ctx = cranelift_codegen::Context::for_function(func);

        ctx.compile(&*isa, &mut ControlPlane::default()).unwrap();
        ctx.compiled_code()
            .unwrap()
            .create_unwind_info(&*isa)
            .unwrap()
            .expect("a function with a frame has unwind information")
    }

    #[test]
    fn system_v_unwind_information_is_read_back_as_it_was_written() {
        for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
            let info = unwind_of(target);
            let bytes = to_bytes(&info).expect("System V information is kept");

            assert_eq!(from_bytes(&bytes), Some(info), "{target}");
        }
    }

    #[test]
    fn bytes_that_are_not_unwind_information_are_not_read() {
        assert_eq!(from_bytes(b"not unwind information"), None);
    }

    #[test]
    fn unwind_information_is_kept_in_a_few_bytes_and_only_whole() {
        let info = unwind_of("x86_64-unknown-linux-gnu");
        let bytes = to_bytes(&info).expect("System V information is kept");

        assert!(bytes.len() < 64, "{} bytes", bytes.len());
        assert_eq!(to_bytes(&from_bytes(&bytes).unwrap()), Some(bytes.clone()));

        // A cut, a longer form and a changed variant are not read.
        for cut in 0..bytes.len() {
            assert_eq!(from_bytes(&bytes[..cut]), None, "cut at {cut}");
        }

        let mut longer = bytes.clone();

        longer.push(0);
        assert_eq!(from_bytes(&longer), None);
    }
}
