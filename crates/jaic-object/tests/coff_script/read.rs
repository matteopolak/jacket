//! Ours: reads a COFF object into plain tables, byte by byte from the PE/COFF specification, so
//! tests can look at exactly what the writer wrote (and compare it with another assembler's).
#![allow(
    clippy::disallowed_methods,
    reason = "COFF objects for x86-64 and arm64 are little-endian"
)]

/// A section of the file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Section {
    pub(crate) name: String,
    pub(crate) characteristics: u32,
    pub(crate) size: u32,
    /// Empty when the section has no file bytes.
    pub(crate) data: Vec<u8>,
    /// Offset, symbol index and type of each relocation.
    pub(crate) relocs: Vec<(u32, u32, u16)>,
}

/// A symbol table entry with its auxiliary records.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Symbol {
    pub(crate) index: usize,
    pub(crate) name: String,
    pub(crate) value: u32,
    pub(crate) section: i16,
    pub(crate) ty: u16,
    pub(crate) class: u8,
    pub(crate) aux: Vec<[u8; 18]>,
}

/// A whole object.
#[derive(Debug)]
pub(crate) struct Tables {
    pub(crate) machine: u16,
    pub(crate) timestamp: u32,
    pub(crate) sections: Vec<Section>,
    pub(crate) symbols: Vec<Symbol>,
}

impl Tables {
    pub(crate) fn section(&self, name: &str) -> &Section {
        self.sections
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("no section {name}"))
    }

    pub(crate) fn symbol(&self, name: &str) -> &Symbol {
        self.symbols
            .iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| panic!("no symbol {name}"))
    }

    /// The name of the symbol at table index `index`.
    pub(crate) fn name_at(&self, index: u32) -> &str {
        &self
            .symbols
            .iter()
            .find(|s| s.index == index as usize)
            .unwrap_or_else(|| panic!("no symbol at {index}"))
            .name
    }
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn cstr(b: &[u8], at: usize) -> String {
    let end = b[at..].iter().position(|c| *c == 0).unwrap() + at;

    String::from_utf8(b[at..end].to_vec()).unwrap()
}

/// Reads `bytes`.
pub(crate) fn read(bytes: &[u8]) -> Tables {
    let (count, symtab, symbols) = (
        u16_at(bytes, 2) as usize,
        u32_at(bytes, 8) as usize,
        u32_at(bytes, 12) as usize,
    );
    let strings = symtab + 18 * symbols;

    assert_eq!(u16_at(bytes, 16), 0, "no optional header");
    assert!(strings + 4 <= bytes.len());
    assert_eq!(
        u32_at(bytes, strings) as usize,
        bytes.len() - strings,
        "the string table size covers the table"
    );
    let string = |off: u32| cstr(bytes, strings + off as usize);
    let name = |f: &[u8]| {
        if f[..4] == [0; 4] {
            string(u32_at(f, 4))
        } else if f[0] == b'/' {
            string(
                std::str::from_utf8(&f[1..])
                    .unwrap()
                    .trim_end_matches('\0')
                    .parse()
                    .unwrap(),
            )
        } else {
            String::from_utf8(f.iter().copied().take_while(|c| *c != 0).collect()).unwrap()
        }
    };
    let mut sections = Vec::new();

    for i in 0..count {
        let h = &bytes[20 + 40 * i..60 + 40 * i];
        let (size, at, rel_at, nrel, chars) = (
            u32_at(h, 16),
            u32_at(h, 20) as usize,
            u32_at(h, 24) as usize,
            u16_at(h, 32) as usize,
            u32_at(h, 36),
        );
        let mut relocs = Vec::new();
        let (mut first, mut n) = (rel_at, nrel);

        if chars & 0x0100_0000 != 0 {
            assert_eq!(nrel, 0xffff);
            n = u32_at(bytes, rel_at) as usize - 1;
            first += 10;
        }

        for r in 0..n {
            let b = &bytes[first + 10 * r..];

            relocs.push((u32_at(b, 0), u32_at(b, 4), u16_at(b, 8)));
        }

        let uninit = chars & 0x80 != 0;

        sections.push(Section {
            name: name(&h[..8]),
            characteristics: chars,
            size,
            data: if uninit || at == 0 {
                assert!(uninit || size == 0);
                Vec::new()
            } else {
                bytes[at..at + size as usize].to_vec()
            },
            relocs,
        });
    }

    let mut table = Vec::new();
    let mut i = 0;

    while i < symbols {
        let b = &bytes[symtab + 18 * i..];
        let aux = b[17] as usize;

        table.push(Symbol {
            index: i,
            name: name(&b[..8]),
            value: u32_at(b, 8),
            section: u16_at(b, 12) as i16,
            ty: u16_at(b, 14),
            class: b[16],
            aux: (1..=aux)
                .map(|k| b[18 * k..18 * k + 18].try_into().unwrap())
                .collect(),
        });
        i += 1 + aux;
    }

    Tables {
        machine: u16_at(bytes, 0),
        timestamp: u32_at(bytes, 4),
        sections,
        symbols: table,
    }
}
