//! DWARF for Cranelift builds, written by `jaic-dwarf` into the object `cranelift-object`
//! produced.
//!
//! The lowering tags each instruction with an index into its function's [`SrcLoc`] table and
//! records where each named variable lives ([`Home`]). After compilation Cranelift reports the
//! code range of every tag and the frame offset of every stack slot ([`func_debug`]); [`emit`]
//! has `jaic-dwarf` describe them and installs the sections.
use std::rc::Rc;

use cranelift_codegen::ir::StackSlot;
use jaic::fxhash::HashMap;
use jaic::ir::Program;
use jaic_dwarf::Encoded;
pub(crate) use jaic_dwarf::{FuncDebug, SrcLoc, first_line};
use jaic_dwarf::{RelocationTarget, SectionId as DwarfSection};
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
    first_line: Option<u32>,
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
        first_line,
        locs,
        ranges,
        vars,
        size: buffer.data().len() as u32,
        frame_size,
        frame_local: None,
    }
}

/// A section's bytes and the relocations they need, as `gimli`'s `.eh_frame` writer produces them.
#[derive(Clone)]
pub(crate) struct SectionWriter {
    pub(crate) data: gimli::write::EndianVec<gimli::RunTimeEndian>,
    pub(crate) relocs: Vec<gimli::write::Relocation>,
}

impl gimli::write::RelocateWriter for SectionWriter {
    type Writer = gimli::write::EndianVec<gimli::RunTimeEndian>;

    fn writer(&self) -> &Self::Writer {
        &self.data
    }

    fn writer_mut(&mut self) -> &mut Self::Writer {
        &mut self.data
    }

    fn relocate(&mut self, relocation: gimli::write::Relocation) {
        self.relocs.push(relocation);
    }
}

/// Where in the object a function or global starts.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) symbol: SymbolId,
}

/// The (segment, section) names of a Mach-O section.
type SegmentAndSection = (Vec<u8>, Vec<u8>);

/// A section's address, file offset and size in the written object.
type SectionPlace = (u64, u64, u64);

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
    globals: &[Option<Place>],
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
    let globals: Vec<_> = globals
        .iter()
        .map(|g| g.map(|g| symbol(object, g)))
        .collect();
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
    let mut ids: HashMap<DwarfSection, SectionId> = HashMap::default();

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
    for (id, data, relocations) in encoded.sections {
        let id = &id;
        let section = ids[id];

        // The object checks each relocation against the section's size.
        object.set_section_data(section, data, 1);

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

                    let target = object.section_symbol(target);

                    add_absolute(object, section, r.offset, r.size, target, addend)?;
                }
                RelocationTarget::Section(to) => {
                    // Mach-O debug sections stay in the objects and are never linked
                    // together: an offset into another one is final as it is.
                    if macho {
                        layout.write_uint(
                            &mut object.section_mut(section).data_mut()
                                [r.offset..r.offset + r.size as usize],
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

                        let to = object.section_symbol(to);

                        add_absolute(object, section, r.offset, r.size, to, r.addend)?;
                    }
                }
            }
        }
    }

    Ok(patches)
}

/// An absolute relocation of `size` bytes at `offset` in `section`, to `symbol` plus `addend`.
fn add_absolute(
    object: &mut Object<'static>,
    section: SectionId,
    offset: usize,
    size: u8,
    symbol: SymbolId,
    addend: i64,
) -> R<()> {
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
        .map_err(|e| format!("could not write debug information: {e}").into())
}

/// Add each section's address to the values that point into it, in the Mach-O object written at
/// `path`. Relocations in debug sections are against sections, and on Mach-O the value in place
/// is the address the relocation resolves to in the object, as lldb and `dsymutil` read it; the
/// object writer stores only the offset.
///
/// Only the headers and one debug section at a time are read, patched and written back, so the
/// object is not held in memory whole.
pub(crate) fn patch_macho(
    path: &std::path::Path,
    patches: &[Patch],
    layout: &jaic::layout::DataLayout,
) -> R<()> {
    use std::io::{Read, Seek, SeekFrom, Write};

    use object::{Object as _, ObjectSection as _};

    if patches.is_empty() {
        return Ok(());
    }

    let failed = |reason: &dyn std::fmt::Display| format!("could not patch the object: {reason}");
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|e| failed(&jaic::io_reason(&e)))?;
    // Section address, file offset and size, by (segment, section).
    let mut sections: HashMap<SegmentAndSection, SectionPlace> = HashMap::default();

    {
        let cache = object::read::ReadCache::new(&file);
        let parsed = object::File::parse(&cache).map_err(|e| failed(&e))?;

        for s in parsed.sections() {
            let segment = s
                .segment_name_bytes()
                .map_err(|e| e.to_string())?
                .unwrap_or_default()
                .to_vec();
            let name = s.name_bytes().map_err(|e| e.to_string())?.to_vec();
            let (offset, size) = s.file_range().unwrap_or((0, 0));

            sections.insert((segment, name), (s.address(), offset, size));
        }
    }

    let mut by_section: Vec<(&'static str, Vec<&Patch>)> = Vec::new();

    for p in patches {
        match by_section
            .iter_mut()
            .find(|(name, _)| *name == p.debug_section)
        {
            Some((_, list)) => list.push(p),
            None => by_section.push((p.debug_section, vec![p])),
        }
    }

    for (name, list) in by_section {
        let key = (b"__DWARF".to_vec(), name.as_bytes().to_vec());
        let Some(&(_, base, size)) = sections.get(&key) else {
            return Err(format!("no section `{name}`").into());
        };
        let mut bytes = vec![0; size as usize];

        file.seek(SeekFrom::Start(base))
            .and_then(|_| file.read_exact(&mut bytes))
            .map_err(|e| failed(&jaic::io_reason(&e)))?;

        for p in list {
            let Some(&(target, ..)) = sections.get(&*p.target) else {
                return Err(
                    format!("no section `{}`", String::from_utf8_lossy(&p.target.1)).into(),
                );
            };

            if target == 0 {
                continue;
            }

            let value = layout.read_u64(&bytes[p.offset..p.offset + 8]);

            layout.write_u64(&mut bytes[p.offset..p.offset + 8], value + target);
        }

        file.seek(SeekFrom::Start(base))
            .and_then(|_| file.write_all(&bytes))
            .map_err(|e| failed(&jaic::io_reason(&e)))?;
    }

    Ok(())
}

fn section_name(id: DwarfSection, macho: bool) -> String {
    if macho {
        macho_name(id).to_string()
    } else {
        id.name().to_string()
    }
}

/// `__debug_info` for `.debug_info`.
fn macho_name(id: DwarfSection) -> &'static str {
    match id {
        DwarfSection::DebugAbbrev => "__debug_abbrev",
        DwarfSection::DebugInfo => "__debug_info",
        DwarfSection::DebugLine => "__debug_line",
        DwarfSection::DebugRanges => "__debug_ranges",
    }
}

#[cfg(test)]
mod tests {
    use object::write::{Object, StandardSection};
    use object::{Architecture, BinaryFormat, Endianness, SectionKind};

    use super::*;

    /// The values in a Mach-O object's debug sections that point into another section get that
    /// section's address added in the file, and nothing else in the file changes.
    #[test]
    fn macho_debug_addresses_are_patched_in_the_written_file() {
        let mut object = Object::new(
            BinaryFormat::MachO,
            Architecture::X86_64,
            Endianness::Little,
        );
        let text = object.section_id(StandardSection::Text);
        let data = object.section_id(StandardSection::Data);
        let info = object.add_section(
            b"__DWARF".to_vec(),
            b"__debug_info".to_vec(),
            SectionKind::Debug,
        );

        object.append_section_data(text, &[0x90; 100], 16);
        object.append_section_data(data, &[7; 64], 16);
        object.set_section_data(info, vec![1; 32], 1);

        let dir = test_support::TempDir::new("macho-patch");
        let path = dir.join("patch.o");
        let file = std::fs::File::create(&path).unwrap();

        object.write_stream(std::io::BufWriter::new(file)).unwrap();
        let before = std::fs::read(&path).unwrap();
        let (address, info_at) = {
            use object::{Object as _, ObjectSection as _};

            let parsed = object::File::parse(&*before).unwrap();
            let data = parsed.section_by_name("__data").unwrap();
            let info = parsed.section_by_name("__debug_info").unwrap();

            (data.address(), info.file_range().unwrap().0 as usize)
        };

        assert_ne!(address, 0, "the data section is laid out after the text");
        let target: Rc<SegmentAndSection> = Rc::new((b"__DATA".to_vec(), b"__data".to_vec()));
        let patches = [8, 24].map(|offset| Patch {
            debug_section: "__debug_info",
            offset,
            target: Rc::clone(&target),
        });
        let layout = jaic::layout::DataLayout::lp64_little();

        patch_macho(&path, &patches, &layout).unwrap();

        let after = std::fs::read(&path).unwrap();
        let base = layout.read_u64(&[1; 8]);

        assert_eq!(after.len(), before.len());

        for (i, (a, b)) in after.iter().zip(&before).enumerate() {
            let patched = [8, 24]
                .iter()
                .any(|&o| (info_at + o..info_at + o + 8).contains(&i));

            assert!(
                a == b || patched,
                "byte {i} changed outside the patched values"
            );
        }

        for offset in [8, 24] {
            let at = info_at + offset;
            let value = layout.read_u64(&after[at..at + 8]);

            assert_eq!(value, base + address);
        }
    }
}
