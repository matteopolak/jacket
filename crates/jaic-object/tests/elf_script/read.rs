//! Ours: reads an ELF object into plain tables so tests can compare two objects.
use std::collections::BTreeMap;

use object::read::elf::{ElfFile64, SectionHeader, Sym};
use object::{LittleEndian as LE, Object, ObjectSection, ObjectSymbol, RelocationTarget};

/// A section: type, flags, alignment, size, bytes (empty for `NOBITS`).
pub(crate) type Sec = (u32, u64, u64, u64, Vec<u8>);

/// A symbol: name, binding, type, other, section name, value, size.
pub(crate) type Sym6 = (String, u8, u8, u8, String, u64, u64);

/// A relocation: offset, type, what it names, addend. A named symbol is `sym:NAME`, a local one
/// is its section and offset (`sec:NAME+OFFSET`), so objects that differ in which they use agree.
pub(crate) type Rel = (u64, u32, String, i64);

/// What a test compares.
#[derive(Debug, PartialEq)]
pub(crate) struct Tables {
    pub(crate) sections: BTreeMap<String, Sec>,
    pub(crate) symbols: Vec<Sym6>,
    pub(crate) relocs: BTreeMap<String, Vec<Rel>>,
}

/// Sections that hold the file's own tables.
fn meta(name: &str) -> bool {
    name.is_empty()
        || name.starts_with(".rela")
        || matches!(name, ".symtab" | ".strtab" | ".shstrtab" | ".symtab_shndx")
}

/// Reads `bytes`; sections for which `keep` is false are left out.
pub(crate) fn read(bytes: &[u8], keep: impl Fn(&str) -> bool) -> Tables {
    let file = ElfFile64::<LE>::parse(bytes).unwrap();
    let header = file.elf_header();
    let table = file.elf_section_table();
    let mut sections = BTreeMap::new();
    let mut relocs = BTreeMap::new();

    for (i, sh) in table.iter().enumerate() {
        let name = String::from_utf8_lossy(table.section_name(LE, sh).unwrap()).into_owned();

        if meta(&name) || !keep(&name) {
            continue;
        }

        let sec = file.section_by_index(object::SectionIndex(i)).unwrap();
        let data = if sh.sh_type(LE) == object::elf::SHT_NOBITS {
            Vec::new()
        } else {
            sec.data().unwrap().to_vec()
        };

        sections.insert(
            name.clone(),
            (
                sh.sh_type(LE),
                sh.sh_flags(LE),
                sh.sh_addralign(LE),
                sh.sh_size(LE),
                data,
            ),
        );

        let mut list: Vec<Rel> = sec
            .relocations()
            .map(|(off, r)| {
                let object::RelocationFlags::Elf {
                    r_type,
                } = r.flags()
                else {
                    panic!("not ELF")
                };
                let target = match r.target() {
                    RelocationTarget::Symbol(s) => describe(&file, s, r.addend()),
                    RelocationTarget::Section(s) => {
                        let s = file.section_by_index(s).unwrap();

                        format!("sec:{}+{}", s.name().unwrap(), r.addend())
                    }
                    other => panic!("{other:?}"),
                };

                let addend = if target.starts_with("sec:") {
                    0
                } else {
                    r.addend()
                };

                (off, r_type, target, addend)
            })
            .collect();

        list.sort();
        relocs.insert(name, list);
    }

    let mut symbols = Vec::new();

    for sym in file.symbols() {
        let elf = file.elf_symbol_table().symbol(sym.index()).unwrap();
        let ty = elf.st_type();

        if ty == object::elf::STT_SECTION || ty == object::elf::STT_FILE || sym.index().0 == 0 {
            continue;
        }

        // Arm mapping symbols (`$d`, `$x`) mark data in code; the writer makes none.
        if sym.name().unwrap().starts_with('$') {
            continue;
        }

        let section = sym
            .section_index()
            .map(|i| {
                file.section_by_index(i)
                    .unwrap()
                    .name()
                    .unwrap()
                    .to_string()
            })
            .unwrap_or_default();

        symbols.push((
            sym.name().unwrap().to_string(),
            elf.st_bind(),
            ty,
            elf.st_other(),
            section,
            sym.address(),
            sym.size(),
        ));
    }

    symbols.sort();
    let _ = header;

    Tables {
        sections,
        symbols,
        relocs,
    }
}

fn describe(file: &ElfFile64<'_, LE>, s: object::SymbolIndex, addend: i64) -> String {
    let sym = file.symbol_by_index(s).unwrap();
    let elf = file.elf_symbol_table().symbol(s).unwrap();
    let local = elf.st_bind() == object::elf::STB_LOCAL;

    match sym.section_index() {
        Some(sec) if local => {
            let name = file
                .section_by_index(sec)
                .unwrap()
                .name()
                .unwrap()
                .to_string();
            let at = if elf.st_type() == object::elf::STT_SECTION {
                0
            } else {
                sym.address()
            };

            format!("sec:{name}+{}", at as i64 + addend)
        }
        _ => format!("sym:{}", sym.name().unwrap()),
    }
}
