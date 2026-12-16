//! DWARF for Cranelift builds, written by `jaic-dwarf` into the object `cranelift-object`
//! produced.
//!
//! The lowering tags each instruction with an index into its function's [`SrcLoc`] table and
//! records where each named variable lives ([`Home`]). After compilation Cranelift reports the
//! code range of every tag and the frame offset of every stack slot ([`func_debug`]); [`emit`]
//! has `jaic-dwarf` describe them and installs the sections.
use std::rc::Rc;

use cranelift_codegen::ir::StackSlot;
use gimli::write::RelocationTarget;
use jaic::fxhash::HashMap;
use jaic::ir::Program;
use jaic_dwarf::Encoded;
pub(crate) use jaic_dwarf::{FuncDebug, SectionWriter, SrcLoc, absolute_path, first_line};
use object::write::{Object, Relocation as ObjReloc, SectionId, SymbolId, SymbolSection};
use object::{
    BinaryFormat, RelocationEncoding, RelocationFlags, RelocationKind, SectionKind, SymbolScope,
};

use super::R;

/// Where a named variable lives.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Home {
    /// In this stack slot.
    Slot(StackSlot),
    /// At the address stored in this stack slot.
    Pointer(StackSlot),
}

/// The debug information of a compiled function: `homes` resolved against the frame Cranelift
/// laid out.
pub(crate) fn func_debug(
    index: usize,
    name: String,
    locs: Vec<SrcLoc>,
    homes: &[Option<Home>],
    compiled: &cranelift_codegen::CompiledCode,
) -> FuncDebug {
    let buffer = &compiled.buffer;
    let ranges = buffer
        .get_srclocs_sorted()
        .iter()
        .filter(|r| !r.loc.is_default() && r.start < r.end)
        .map(|r| (r.start, r.end, r.loc.bits()))
        .collect();
    let frame_size = buffer.frame_layout().map_or(0, |f| f.frame_to_fp_offset);
    let vars = match buffer.frame_layout() {
        Some(frame) => homes
            .iter()
            .map(|home| {
                let (slot, deref) = match (*home)? {
                    Home::Slot(s) => (s, false),
                    Home::Pointer(s) => (s, true),
                };
                let offset =
                    i64::from(frame.stackslots[slot].offset) - i64::from(frame.frame_to_fp_offset);

                Some((offset, deref))
            })
            .collect(),
        None => Vec::new(),
    };

    FuncDebug {
        index,
        name,
        locs,
        ranges,
        vars,
        size: buffer.data().len() as u32,
        frame_size,
    }
}

/// Where in the object a function or global starts.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) symbol: SymbolId,
}

/// The (segment, section) names of a Mach-O section.
type SegmentAndSection = (Vec<u8>, Vec<u8>);

/// A value in a debug section to raise by the address of the section it points into, which the
/// object writer only knows when it lays the file out (Mach-O; [`patch_macho`]).
pub(crate) struct Patch {
    debug_section: &'static str,
    offset: usize,
    /// The (segment, section) pointed into.
    target: Rc<SegmentAndSection>,
}

/// Write debug information for `funcs` (and the program's globals, at `globals[i]`) into
/// `object`. Returns the values to patch once the object is laid out.
pub(crate) fn emit(
    object: &mut Object<'static>,
    program: &Program,
    arch: jaic::abi::Arch,
    funcs: Vec<(Place, FuncDebug)>,
    globals: &[Place],
    layout: &jaic::layout::DataLayout,
) -> R<Vec<Patch>> {
    let symbol = |object: &Object, place: Place| jaic_dwarf::Symbol {
        symbol: place.symbol,
        external: matches!(
            object.symbol(place.symbol).scope,
            SymbolScope::Linkage | SymbolScope::Dynamic
        ),
    };
    let funcs: Vec<_> = funcs
        .into_iter()
        .map(|(place, f)| (symbol(object, place), f))
        .collect();
    let globals: Vec<_> = globals.iter().map(|&g| symbol(object, g)).collect();
    let encoded = jaic_dwarf::describe(program, arch, "jaic (Cranelift)", &funcs, &globals)?;

    install(encoded, object, layout)
}

/// Write the sections into `object`. Returns the values to patch once it is laid out.
fn install(
    encoded: Encoded<SymbolId>,
    object: &mut Object<'static>,
    layout: &jaic::layout::DataLayout,
) -> R<Vec<Patch>> {
    let macho = object.format() == BinaryFormat::MachO;
    let mut ids: HashMap<gimli::SectionId, SectionId> = HashMap::default();

    for (id, ..) in &encoded.sections {
        let segment = object.segment_name(object::write::StandardSegment::Debug);
        let name = section_name(*id, macho);
        let section = object.add_section(segment.to_vec(), name.into_bytes(), SectionKind::Debug);

        ids.insert(*id, section);
    }

    let mut patches = Vec::new();
    let mut pointed: HashMap<SectionId, Rc<SegmentAndSection>> = HashMap::default();
    let symbols = encoded.symbols;

    // Each section's bytes move into the object, so the encoded copy is not held beside it.
    for (id, mut data, relocations) in encoded.sections {
        let id = &id;
        let section = ids[id];
        let mut relocs = Vec::new();

        for r in &relocations {
            match r.target {
                RelocationTarget::Symbol(i) => {
                    let symbol = object.symbol(symbols[i]);
                    let SymbolSection::Section(target) = symbol.section else {
                        return Err(format!(
                            "debug information refers to `{}`, which is not defined here",
                            String::from_utf8_lossy(&symbol.name)
                        )
                        .into());
                    };
                    let addend = r.addend + symbol.value as i64;

                    if macho {
                        let pointed = pointed.entry(target).or_insert_with(|| {
                            let section = object.section(target);

                            Rc::new((
                                section.segment().unwrap_or_default().as_bytes().to_vec(),
                                section.name().unwrap_or_default().as_bytes().to_vec(),
                            ))
                        });

                        patches.push(Patch {
                            debug_section: macho_name(*id),
                            offset: r.offset,
                            target: Rc::clone(pointed),
                        });
                    }

                    relocs.push((r.offset, r.size, object.section_symbol(target), addend));
                }
                RelocationTarget::Section(to) => {
                    // Mach-O debug sections stay in the objects and are never linked
                    // together: an offset into another one is final as it is.
                    if macho {
                        layout.write_uint(
                            &mut data[r.offset..r.offset + r.size as usize],
                            r.addend as u64,
                        );
                    } else {
                        let Some(&to) = ids.get(&to) else {
                            return Err(format!(
                                "debug information refers to an empty {}",
                                to.name()
                            )
                            .into());
                        };

                        relocs.push((r.offset, r.size, object.section_symbol(to), r.addend));
                    }
                }
            }
        }

        object.set_section_data(section, data, 1);

        for (offset, size, symbol, addend) in relocs {
            object
                .add_relocation(
                    section,
                    ObjReloc {
                        offset: offset as u64,
                        symbol,
                        addend,
                        flags: RelocationFlags::Generic {
                            kind: RelocationKind::Absolute,
                            encoding: RelocationEncoding::Generic,
                            size: size * 8,
                        },
                    },
                )
                .map_err(|e| format!("could not write debug information: {e}"))?;
        }
    }

    Ok(patches)
}

/// Add each section's address to the values that point into it, in the written Mach-O object
/// `bytes`. Relocations in debug sections are against sections, and on Mach-O the value in
/// place is the address the relocation resolves to in the object, as lldb and `dsymutil` read
/// it; the object writer stores only the offset.
pub(crate) fn patch_macho(
    bytes: &mut [u8],
    patches: &[Patch],
    layout: &jaic::layout::DataLayout,
) -> R<()> {
    use object::{Object as _, ObjectSection as _};

    if patches.is_empty() {
        return Ok(());
    }

    let file =
        object::File::parse(&*bytes).map_err(|e| format!("could not read the object: {e}"))?;
    let mut sections: HashMap<(Vec<u8>, Vec<u8>), (u64, u64)> = HashMap::default();

    for s in file.sections() {
        let segment = s
            .segment_name_bytes()
            .map_err(|e| e.to_string())?
            .unwrap_or_default()
            .to_vec();
        let name = s.name_bytes().map_err(|e| e.to_string())?.to_vec();
        let offset = s.file_range().map_or(0, |(offset, _)| offset);

        sections.insert((segment, name), (s.address(), offset));
    }

    drop(file);

    for p in patches {
        let Some(&(target, _)) = sections.get(&*p.target) else {
            return Err(format!("no section `{}`", String::from_utf8_lossy(&p.target.1)).into());
        };

        if target == 0 {
            continue;
        }

        let key = (b"__DWARF".to_vec(), p.debug_section.as_bytes().to_vec());
        let Some(&(_, base)) = sections.get(&key) else {
            return Err(format!("no section `{}`", p.debug_section).into());
        };
        let at = base as usize + p.offset;
        let value = layout.read_u64(&bytes[at..at + 8]);

        layout.write_u64(&mut bytes[at..at + 8], value + target);
    }

    Ok(())
}

fn section_name(id: gimli::SectionId, macho: bool) -> String {
    if macho {
        macho_name(id).to_string()
    } else {
        id.name().to_string()
    }
}

/// `__debug_info` for `.debug_info`.
fn macho_name(id: gimli::SectionId) -> &'static str {
    match id {
        gimli::SectionId::DebugAbbrev => "__debug_abbrev",
        gimli::SectionId::DebugInfo => "__debug_info",
        gimli::SectionId::DebugLine => "__debug_line",
        gimli::SectionId::DebugRanges => "__debug_ranges",
        gimli::SectionId::DebugStr => "__debug_str",
        gimli::SectionId::DebugLineStr => "__debug_line_str",
        gimli::SectionId::DebugLoc => "__debug_loc",
        gimli::SectionId::DebugRngLists => "__debug_rnglists",
        gimli::SectionId::DebugLocLists => "__debug_loclists",
        gimli::SectionId::DebugFrame => "__debug_frame",
        _ => "__debug_other",
    }
}
