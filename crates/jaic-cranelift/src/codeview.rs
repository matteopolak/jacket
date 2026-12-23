//! `CodeView` for Cranelift's Windows objects: `jaic-codeview` writes the records through the
//! object sink, and [`Adapter`] is the sink over `object::write` that carries the few calls it
//! makes (`section`, `append`, `reloc`).
use jaic::ir::Program;
use jaic_codeview::{CodeView, Symbol};
use jaic_object::{
    Binding, Format, Machine, ObjectError, ObjectSink, ObjectSpec, RelocKind, RelocTarget,
    SectionId as SinkSection, SectionKind, SymId, SymKind, SymbolNames,
};
use object::pe::{
    IMAGE_REL_AMD64_SECREL, IMAGE_REL_AMD64_SECTION, IMAGE_REL_ARM64_SECREL,
    IMAGE_REL_ARM64_SECTION,
};
use object::write::{Object, Relocation, SectionId, SymbolId};
use object::{RelocationFlags, SymbolScope};

use super::R;
use super::debuginfo::{FuncDebug, Place};

/// The producer name in `S_COMPILE3`.
const PRODUCER: &str = "jaic (Cranelift)";

/// Write the `CodeView` sections for `funcs` (and the program's globals, at `globals[i]`) into
/// `object`.
pub(crate) fn emit(
    object: &mut Object<'static>,
    program: &Program,
    arch: jaic::abi::Arch,
    funcs: Vec<(Place, FuncDebug)>,
    globals: &[Option<Place>],
) -> R<()> {
    let machine = match arch {
        jaic::abi::Arch::Aarch64 => Machine::A64,
        _ => Machine::X64,
    };
    let mut adapter = Adapter {
        spec: ObjectSpec {
            format: Format::Coff,
            machine,
            macos_min: None,
            function_sections: false,
        },
        object,
        symbols: Vec::new(),
        sections: Vec::new(),
    };
    let mut writer = CodeView::new(machine, PRODUCER);

    for (place, f) in funcs {
        let symbol = adapter.symbol_of(place);

        writer.function(symbol.sym, symbol.external, f);
    }

    let globals: Vec<Option<Symbol>> = globals
        .iter()
        .map(|p| p.map(|p| adapter.symbol_of(p)))
        .collect();

    writer.finish(
        program,
        &|id| globals.get(id.0 as usize).copied().flatten(),
        &mut adapter,
    )?;
    Ok(())
}

/// An [`ObjectSink`] over `object::write` for what `CodeView` does: make its two sections,
/// append bytes to them and relocate against symbols that already exist. A [`SymId`] is the
/// index of the object's symbol in `symbols`.
struct Adapter<'o> {
    spec: ObjectSpec,
    object: &'o mut Object<'static>,
    symbols: Vec<SymbolId>,
    /// The sections made so far: the kind asked for and the object's section.
    sections: Vec<(SectionKind<'static>, SectionId)>,
}

impl Adapter<'_> {
    /// The sink's id for the object's symbol of `place`, and whether it is visible outside.
    fn symbol_of(&mut self, place: Place) -> Symbol {
        let external = matches!(
            self.object.symbol(place.symbol).scope,
            SymbolScope::Linkage | SymbolScope::Dynamic
        );

        self.symbols.push(place.symbol);
        Symbol {
            sym: SymId(self.symbols.len() as u32 - 1),
            external,
        }
    }
}

impl<'a> ObjectSink<'a> for Adapter<'_> {
    fn spec(&self) -> &ObjectSpec {
        &self.spec
    }

    fn section(&mut self, kind: SectionKind<'_>, align: u32) -> SinkSection {
        let (kind, name): (SectionKind<'static>, &[u8]) = match kind {
            SectionKind::CodeViewSymbols => (SectionKind::CodeViewSymbols, b".debug$S"),
            SectionKind::CodeViewTypes => (SectionKind::CodeViewTypes, b".debug$T"),
            other => panic!("the Cranelift adapter makes only CodeView sections, not {other:?}"),
        };

        if let Some(i) = self.sections.iter().position(|(k, _)| *k == kind) {
            return SinkSection(i as u32);
        }

        let section =
            self.object
                .add_section(Vec::new(), name.to_vec(), object::SectionKind::Debug);

        self.object
            .section_mut(section)
            .set_data(Vec::new(), u64::from(align));
        self.sections.push((kind, section));
        SinkSection(self.sections.len() as u32 - 1)
    }

    fn append(&mut self, section: SinkSection, bytes: &[u8], align: u32) -> u64 {
        let id = self.sections[section.0 as usize].1;

        self.object.append_section_data(id, bytes, u64::from(align))
    }

    fn append_zero(&mut self, _: SinkSection, _: u64, _: u32) -> u64 {
        panic!("the Cranelift adapter appends bytes only")
    }

    fn symbol(&mut self, _: &str, _: Binding, _: SymKind) -> SymId {
        panic!("the Cranelift adapter has the symbols Cranelift made and declares none")
    }

    fn local_symbols(&mut self, _: u32, _: SymKind, _: SymbolNames<'a>) -> SymId {
        panic!("the Cranelift adapter has the symbols Cranelift made and declares none")
    }

    fn define(&mut self, _: SymId, _: SinkSection, _: u64, _: u64) {
        panic!("the Cranelift adapter has the symbols Cranelift made and defines none")
    }

    fn reloc(
        &mut self,
        section: SinkSection,
        offset: u64,
        kind: RelocKind,
        target: RelocTarget,
        addend: i64,
    ) {
        let arm = self.spec.machine == Machine::A64;
        let typ = match (kind, arm) {
            (RelocKind::CoffSecRel32, false) => IMAGE_REL_AMD64_SECREL,
            (RelocKind::CoffSecRel32, true) => IMAGE_REL_ARM64_SECREL,
            (RelocKind::CoffSection16, false) => IMAGE_REL_AMD64_SECTION,
            (RelocKind::CoffSection16, true) => IMAGE_REL_ARM64_SECTION,
            _ => panic!("the Cranelift adapter relocates CodeView addresses only, not {kind:?}"),
        };
        let RelocTarget::Sym(symbol) = target else {
            panic!("the Cranelift adapter relocates against symbols only")
        };
        let symbol = self.symbols[symbol.0 as usize];

        self.object
            .add_relocation(
                self.sections[section.0 as usize].1,
                Relocation {
                    offset,
                    symbol,
                    addend,
                    flags: RelocationFlags::Coff {
                        typ,
                    },
                },
            )
            .unwrap_or_else(|e| panic!("could not write debug information: {e}"));
    }

    fn finish(self: Box<Self>, _: &std::path::Path) -> Result<(), ObjectError> {
        Err(ObjectError::Missing {
            what: "the Cranelift adapter does not write files; `object::write` does".into(),
        })
    }
}
