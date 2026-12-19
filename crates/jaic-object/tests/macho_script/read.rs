//! Ours: reads a Mach-O object into plain tables so tests can compare two objects. It follows
//! `<mach-o/loader.h>` and `nlist.h` and does not use the writer's code.
#![allow(
    clippy::disallowed_methods,
    reason = "the objects under test are little-endian x86-64 and arm64 Mach-O"
)]
use std::collections::BTreeMap;

/// A section of the segment.
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Sect {
    pub(crate) addr: u64,
    pub(crate) size: u64,
    pub(crate) align: u32,
    pub(crate) flags: u32,
    pub(crate) offset: u32,
    /// Empty for zero-fill sections.
    pub(crate) bytes: Vec<u8>,
}

/// A symbol-table entry, with the section it is in by name (empty when undefined).
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Sym {
    pub(crate) name: String,
    pub(crate) ty: u8,
    pub(crate) sect: String,
    pub(crate) desc: u16,
    pub(crate) value: u64,
}

/// A relocation entry. `target` is the symbol's name, or `sect:SEG,NAME` for a section-relative
/// entry, or `addend:N` for an `ARM64_RELOC_ADDEND`.
#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Rel {
    pub(crate) off: u32,
    pub(crate) pcrel: bool,
    pub(crate) len: u32,
    pub(crate) ext: bool,
    pub(crate) ty: u32,
    pub(crate) target: String,
}

/// What a test compares.
#[derive(Debug, PartialEq)]
pub(crate) struct Tables {
    /// cpu type, cpu subtype, file type, flags, number of load commands.
    pub(crate) header: (u32, u32, u32, u32, u32),
    /// By `SEG,name`; in file order in `order`.
    pub(crate) sections: BTreeMap<String, Sect>,
    pub(crate) order: Vec<String>,
    /// By name.
    pub(crate) symbols: Vec<Sym>,
    /// Entries in table order, by section.
    pub(crate) relocs: BTreeMap<String, Vec<Rel>>,
    /// (platform, minos, sdk) of `LC_BUILD_VERSION`.
    pub(crate) build: Option<(u32, u32, u32)>,
    /// The six index and count fields of `LC_DYSYMTAB`.
    pub(crate) dysymtab: [u32; 6],
    /// The load command numbers in file order.
    pub(crate) commands: Vec<u32>,
    /// (vmaddr, vmsize, fileoff, filesize, segment name) of the segment.
    pub(crate) segment: (u64, u64, u64, u64, String),
    /// The symbols as the table holds them, before sorting, with the string table's length.
    pub(crate) symtab_order: Vec<String>,
    pub(crate) strtab_len: u32,
    pub(crate) file_len: usize,
}

/// A section header as the file has it.
struct RawSect {
    name: String,
    addr: u64,
    size: u64,
    offset: u32,
    align: u32,
    reloff: u32,
    nreloc: u32,
    flags: u32,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

fn cstr(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());

    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// Reads `bytes`; sections for which `keep` is false are left out of `sections` and `relocs`.
pub(crate) fn read(bytes: &[u8], keep: impl Fn(&str) -> bool) -> Tables {
    assert_eq!(u32_at(bytes, 0), 0xfeed_facf, "a 64-bit Mach-O object");
    let header = (
        u32_at(bytes, 4),
        u32_at(bytes, 8),
        u32_at(bytes, 12),
        u32_at(bytes, 24),
        u32_at(bytes, 16),
    );
    let (ncmds, cmds_size) = (u32_at(bytes, 16) as usize, u32_at(bytes, 20) as usize);
    let mut at = 32;
    let mut order = Vec::new();
    let mut raw: Vec<RawSect> = Vec::new();
    let (mut symtab, mut dysymtab, mut build) = ((0, 0, 0, 0), [0; 6], None);
    let mut commands = Vec::new();
    let mut segment = (0, 0, 0, 0, String::new());

    for _ in 0..ncmds {
        let (cmd, size) = (u32_at(bytes, at), u32_at(bytes, at + 4) as usize);

        commands.push(cmd);
        assert_eq!(size % 8, 0, "load commands are 8-aligned");

        match cmd {
            0x19 => {
                segment = (
                    u64_at(bytes, at + 24),
                    u64_at(bytes, at + 32),
                    u64_at(bytes, at + 40),
                    u64_at(bytes, at + 48),
                    cstr(&bytes[at + 8..at + 24]),
                );
                let n = u32_at(bytes, at + 64) as usize;

                assert_eq!(size, 72 + 80 * n);

                for i in 0..n {
                    let s = at + 72 + 80 * i;
                    let name = format!(
                        "{},{}",
                        cstr(&bytes[s + 16..s + 32]),
                        cstr(&bytes[s..s + 16])
                    );

                    order.push(name.clone());
                    raw.push(RawSect {
                        name,
                        addr: u64_at(bytes, s + 32),
                        size: u64_at(bytes, s + 40),
                        offset: u32_at(bytes, s + 48),
                        align: u32_at(bytes, s + 52),
                        reloff: u32_at(bytes, s + 56),
                        nreloc: u32_at(bytes, s + 60),
                        flags: u32_at(bytes, s + 64),
                    });
                }
            }
            0x2 => {
                symtab = (
                    u32_at(bytes, at + 8) as usize,
                    u32_at(bytes, at + 12) as usize,
                    u32_at(bytes, at + 16) as usize,
                    u32_at(bytes, at + 20) as usize,
                );
            }
            0xb => {
                for (i, f) in dysymtab.iter_mut().enumerate() {
                    *f = u32_at(bytes, at + 8 + 4 * i);
                }
            }
            0x32 => {
                build = Some((
                    u32_at(bytes, at + 8),
                    u32_at(bytes, at + 12),
                    u32_at(bytes, at + 16),
                ));
            }
            _ => {}
        }

        at += size;
    }

    assert_eq!(at, 32 + cmds_size);

    let sect_names: Vec<String> = raw.iter().map(|r| r.name.clone()).collect();
    let mut sections = BTreeMap::new();
    let mut relocs = BTreeMap::new();
    let (symoff, nsyms, stroff, strsize) = symtab;
    let sym_name = |i: usize| {
        let e = symoff + 16 * i;
        let strx = u32_at(bytes, e) as usize;

        cstr(&bytes[stroff + strx..stroff + strsize])
    };

    for r in &raw {
        let RawSect {
            name,
            addr,
            size,
            offset,
            align,
            reloff,
            nreloc,
            flags,
        } = r;

        if !keep(name) {
            continue;
        }

        let zerofill = flags & 0xff == 1;
        let data = if zerofill {
            Vec::new()
        } else {
            bytes[*offset as usize..*offset as usize + *size as usize].to_vec()
        };

        sections.insert(
            name.clone(),
            Sect {
                addr: *addr,
                size: *size,
                align: *align,
                flags: *flags,
                offset: *offset,
                bytes: data,
            },
        );

        let mut list = Vec::new();

        for i in 0..*nreloc as usize {
            let e = *reloff as usize + 8 * i;
            let (off, w) = (u32_at(bytes, e), u32_at(bytes, e + 4));
            let (num, ext, ty) = ((w & 0xff_ffff) as usize, w >> 27 & 1 == 1, w >> 28);
            let target = if ty == 10 {
                let v = ((num as i32) << 8) >> 8;

                format!("addend:{v}")
            } else if ext {
                sym_name(num)
            } else {
                format!("sect:{}", sect_names[num - 1])
            };

            list.push(Rel {
                off,
                pcrel: w >> 24 & 1 == 1,
                len: w >> 25 & 3,
                ext,
                ty,
                target,
            });
        }

        relocs.insert(name.clone(), list);
    }

    let mut symtab_order = Vec::new();
    let mut symbols: Vec<Sym> = (0..nsyms)
        .map(|i| {
            let e = symoff + 16 * i;
            let sect = bytes[e + 5] as usize;
            let name = sym_name(i);

            symtab_order.push(name.clone());
            Sym {
                name,
                ty: bytes[e + 4],
                sect: if sect == 0 {
                    String::new()
                } else {
                    sect_names[sect - 1].clone()
                },
                desc: u16::from_le_bytes([bytes[e + 6], bytes[e + 7]]),
                value: u64_at(bytes, e + 8),
            }
        })
        .collect();

    symbols.sort_by(|a, b| a.name.cmp(&b.name));

    Tables {
        header,
        sections,
        order,
        symbols,
        relocs,
        build,
        dysymtab,
        commands,
        segment,
        symtab_order,
        strtab_len: strsize as u32,
        file_len: bytes.len(),
    }
}
