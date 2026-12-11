//! Sections that jaic adds to a TPDE object, such as debug information (`sections.h`), taken by
//! both [`compile_with_sections`](crate::compile_with_sections) and
//! [`Compiled::finish`](crate::jai::Compiled::finish).
use std::ffi::c_char;

/// What a relocation in an added section points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelocTarget {
    /// A symbol, numbered by the call that takes the sections: a
    /// [`Module::syms`](crate::jai::Module::syms) entry, or a [`CodeFunc`](crate::CodeFunc) by
    /// position.
    Symbol(u32),
    /// The start of another section of the same call, by position.
    Section(u32),
}

/// An absolute address of `size` bytes (4 or 8) at `offset` in an added section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugReloc {
    pub offset: u64,
    pub size: u8,
    pub target: RelocTarget,
    pub addend: i64,
}

/// A section to add to the object, such as `.debug_info`.
#[derive(Clone, Debug)]
pub struct DebugSection {
    pub name: &'static str,
    pub bytes: Vec<u8>,
    pub relocs: Vec<DebugReloc>,
}

#[repr(C)]
pub(crate) struct JtDebugReloc {
    offset: u64,
    addend: i64,
    target: u32,
    size: u8,
    to_section: u8,
    pad: [u8; 2],
}

#[repr(C)]
pub(crate) struct JtDebugSection {
    name: *const c_char,
    bytes: *const u8,
    relocs: *const JtDebugReloc,
    name_len: u64,
    size: u64,
    nrelocs: u32,
    pad: u32,
}

/// Sections in C's form, borrowing the bytes of the [`DebugSection`]s they were made from.
pub(crate) struct RawSections {
    sections: Vec<JtDebugSection>,
    _relocs: Vec<Vec<JtDebugReloc>>,
}

impl RawSections {
    pub(crate) fn new(sections: &[DebugSection]) -> Self {
        let relocs: Vec<Vec<JtDebugReloc>> = sections
            .iter()
            .map(|d| {
                d.relocs
                    .iter()
                    .map(|r| {
                        let (target, to_section) = match r.target {
                            RelocTarget::Symbol(i) => (i, 0),
                            RelocTarget::Section(i) => (i, 1),
                        };

                        JtDebugReloc {
                            offset: r.offset,
                            addend: r.addend,
                            target,
                            size: r.size,
                            to_section,
                            pad: [0; 2],
                        }
                    })
                    .collect()
            })
            .collect();
        let sections = sections
            .iter()
            .zip(&relocs)
            .map(|(d, r)| JtDebugSection {
                name: d.name.as_ptr().cast(),
                bytes: d.bytes.as_ptr(),
                relocs: r.as_ptr(),
                name_len: d.name.len() as u64,
                size: d.bytes.len() as u64,
                nrelocs: u32::try_from(r.len()).expect("more than 4G relocations"),
                pad: 0,
            })
            .collect();

        RawSections {
            sections,
            _relocs: relocs,
        }
    }

    pub(crate) fn as_ptr(&self) -> *const JtDebugSection {
        self.sections.as_ptr()
    }

    pub(crate) fn len(&self) -> usize {
        self.sections.len()
    }
}
