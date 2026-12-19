//! The object writers (`crates/jaic-object`) driven by the sink calls a random code generator
//! makes: every format and machine, functions, data and zero-filled sections, defined and
//! external symbols, and relocations of any kind (also kinds the format lacks, which are errors).
//! The input only chooses calls that keep the sink's contract (a relocated field is zero bytes
//! inside appended bytes, a symbol is defined once), so a panic is a bug. A file the writer
//! reports written must parse, leave no scratch file, and hold the bytes that were appended.
use std::path::PathBuf;

use jaic_object::{
    Binding, Format, Machine, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionKind, SymId, SymKind, WasmTy,
};
use object::{Object as _, ObjectSection as _, ObjectSymbol as _};

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn next(&mut self) -> u8 {
        let Some((&b, rest)) = self.0.split_first() else {
            return 0;
        };

        self.0 = rest;
        b
    }

    fn pick<'t, T>(&mut self, items: &'t [T]) -> &'t T {
        &items[usize::from(self.next()) % items.len()]
    }
}

const RELOCS: [RelocKind; 14] = [
    RelocKind::Abs64,
    RelocKind::Abs32,
    RelocKind::Rel32,
    RelocKind::X64Pc32,
    RelocKind::X64Plt32,
    RelocKind::X64GotPcRel,
    RelocKind::A64Call26,
    RelocKind::A64Page21,
    RelocKind::A64PageOff12 {
        scale: 3,
    },
    RelocKind::CoffImageRel32,
    RelocKind::CoffSecRel32,
    RelocKind::WasmFuncIndexLeb,
    RelocKind::WasmMemAddrSleb,
    RelocKind::WasmTableIndexI32,
];

const BINDINGS: [Binding; 4] = [Binding::Local, Binding::Global, Binding::Hidden, Binding::Weak];

/// A chunk that was appended and nothing relocates: where it went and what it holds.
struct Chunk {
    section: SectionKind<'static>,
    at: u64,
    bytes: Vec<u8>,
    relocated: bool,
}

/// A symbol that is defined, where.
struct Defined {
    name: String,
    binding: Binding,
    section: SectionKind<'static>,
    at: u64,
}

pub fn object_write(data: &[u8]) {
    let mut input = Bytes(data);
    let format = *input.pick(&[Format::Elf, Format::MachO, Format::Coff, Format::Wasm]);
    let machine = match format {
        Format::Wasm => *input.pick(&[Machine::Wasm32, Machine::Wasm64]),
        _ => *input.pick(&[Machine::X64, Machine::A64]),
    };
    let spec = ObjectSpec {
        format,
        machine,
        macos_min: input.pick(&[None, Some((11, 0)), Some((14, 2))]).to_owned(),
        function_sections: input.next() & 1 != 0,
    };
    let dir = std::env::temp_dir().join(format!("jai-fuzz-object-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).expect("a scratch folder");

    let (scratch, out) = (dir.join("scratch"), dir.join("a.o"));
    let mut sink = jaic_object::create(spec.clone(), &scratch).expect("a writer for the spec");
    let (chunks, defined, relocs) = script(&mut input, &mut *sink, &spec);

    match sink.finish(&out) {
        Ok(()) => check(&spec, &out, &scratch, &chunks, &defined, relocs),
        Err(_) => {}
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Makes the calls the input describes; returns what was appended and defined.
fn script(input: &mut Bytes<'_>, sink: &mut dyn ObjectSink<'_>, spec: &ObjectSpec) -> (Vec<Chunk>, Vec<Defined>, bool) {
    let wasm = spec.format == Format::Wasm;
    let kinds: [(SectionKind<'static>, u32); 4] = [
        (SectionKind::Text, if wasm { 1 } else { 16 }),
        (SectionKind::ReadOnly, 8),
        (SectionKind::Data, 8),
        (SectionKind::Bss, 8),
    ];
    let mut chunks = Vec::new();
    let mut defined = Vec::new();
    let mut syms: Vec<SymId> = Vec::new();
    let mut relocs = false;

    for n in 0..input.next() % 48 {
        let name = format!("s{n}");
        let binding = *input.pick(&BINDINGS);

        match input.next() % 5 {
            // A function: one append to text, then its definition over exactly that range.
            0 | 1 => {
                let (kind, align) = kinds[0];
                let section = sink.section(kind, align);
                let len = 8 + usize::from(input.next() % 24);
                let relocate = input.next() & 1 != 0;
                let mut code: Vec<u8> = (0..len).map(|_| input.next()).collect();

                if relocate {
                    code[..8].fill(0);
                }

                let at = sink.append(section, &code, align);
                let sym = sink.symbol(&name, binding, SymKind::Func);

                if wasm {
                    sink.wasm_signature(sym, &[WasmTy::I32], &[WasmTy::I32]);
                }

                sink.define(sym, section, at, len as u64);

                if relocate {
                    let kind = *input.pick(&RELOCS);
                    let target = RelocTarget::Sym(*input.pick(&syms.iter().copied().chain([sym]).collect::<Vec<_>>()));
                    let addend = i64::from(input.next() as i8);

                    sink.reloc(section, at, kind, target, addend);
                    relocs = true;
                }

                chunks.push(Chunk {
                    section: kind,
                    at,
                    bytes: code,
                    relocated: relocate,
                });
                defined.push(Defined {
                    name,
                    binding,
                    section: kind,
                    at,
                });
                syms.push(sym);
            }
            // Data in a read-only or writable section.
            2 | 3 => {
                let (kind, align) = kinds[1 + usize::from(input.next() & 1)];
                let section = sink.section(kind, align);
                let len = 8 + usize::from(input.next() % 24);
                let bytes: Vec<u8> = (0..len).map(|_| input.next()).collect();
                let at = sink.append(section, &bytes, align);
                let sym = sink.symbol(&name, binding, SymKind::Data);

                sink.define(sym, section, at, len as u64);
                chunks.push(Chunk {
                    section: kind,
                    at,
                    bytes,
                    relocated: false,
                });
                defined.push(Defined {
                    name,
                    binding,
                    section: kind,
                    at,
                });
                syms.push(sym);
            }
            // A symbol nothing defines.
            _ => syms.push(sink.symbol(&name, Binding::Global, SymKind::Data)),
        }
    }

    let (kind, align) = kinds[3];

    if input.next() & 1 != 0 {
        let section = sink.section(kind, align);
        let size = u64::from(input.next());
        let at = sink.append_zero(section, size, align);
        let sym = sink.symbol("zeroed", Binding::Global, SymKind::Data);

        sink.define(sym, section, at, size);
    }

    (chunks, defined, relocs)
}

/// What a file the writer reports written must satisfy.
fn check(spec: &ObjectSpec, out: &PathBuf, scratch: &PathBuf, chunks: &[Chunk], defined: &[Defined], relocs: bool) {
    let leftovers = std::fs::read_dir(scratch).map(Iterator::count).unwrap_or(0);

    assert_eq!(leftovers, 0, "the scratch files of a finished object are removed");

    let bytes = std::fs::read(out).expect("the object written");
    let file = object::File::parse(&*bytes).unwrap_or_else(|e| panic!("{spec:?} wrote an object that does not parse: {e}"));

    // The sections of the other formats are named by their kind; a wasm module keeps its code
    // and data inside sections the reader names itself, and function sections split a section.
    if spec.format == Format::Wasm || spec.function_sections {
        return;
    }

    for chunk in chunks.iter().filter(|c| !c.relocated) {
        let wanted = match chunk.section {
            SectionKind::Text => object::SectionKind::Text,
            SectionKind::ReadOnly => object::SectionKind::ReadOnlyData,
            _ => object::SectionKind::Data,
        };
        let Some(section) = file.sections().find(|s| s.kind() == wanted) else {
            continue;
        };
        let Ok(content) = section.data() else {
            continue;
        };
        let (at, len) = (chunk.at as usize, chunk.bytes.len());

        if !relocs && let Some(held) = content.get(at..at + len) {
            assert_eq!(held, chunk.bytes, "{:?} at {at:#x} holds other bytes than were appended", chunk.section);
        }
    }

    let prefix = if spec.format == Format::MachO { "_" } else { "" };

    for def in defined.iter().filter(|d| d.binding == Binding::Global) {
        let name = format!("{prefix}{}", def.name);
        let Some(sym) = file.symbols().find(|s| s.name() == Ok(name.as_str())) else {
            panic!("the global symbol {name} is missing from the symbol table");
        };

        assert!(sym.is_definition(), "{name} is defined, yet its entry says it is not (in {:?})", def.section);
        let _ = def.at;
    }
}
