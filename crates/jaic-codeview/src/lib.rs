//! `CodeView` for the Windows objects of jaic's own code generators: `.debug$S` (procedures,
//! lexical blocks, variables, globals, line tables, file table) and `.debug$T` (types), from the
//! same per-function records the DWARF writer reads ([`jaic_dwarf::FuncDebug`]), written through
//! [`ObjectSink`].
//!
//! A generator calls [`CodeView::function`] once per compiled function and [`CodeView::finish`]
//! once at the end. The `direct` backend's `DebugWriter` for Windows MSVC is a thin wrapper of
//! these two (that trait lives in `jaic-direct`, which depends on this crate); Cranelift calls
//! them through an adapter over `object::write`.
//!
//! Frame-relative variables are written against the frame pointer: `rbp` on x86-64, `x29` on
//! arm64.
mod md5;
mod writer;

use jaic::ir::{GlobalId, Program};
use jaic_object::{Machine, ObjectSink, SymId};
use writer::{Section, Writer};

/// A function or global's symbol, and whether it is visible outside its object (a global or a
/// local procedure or data record).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub sym: SymId,
    pub external: bool,
}

/// Collects the functions of one object and writes its `CodeView` sections.
pub struct CodeView {
    machine: Machine,
    producer: String,
    funcs: Vec<(Symbol, jaic_dwarf::FuncDebug)>,
}

impl CodeView {
    /// A writer for an object of `machine` (`X64` or `A64`); `producer` is the compiler's name
    /// in `S_COMPILE3`.
    pub fn new(machine: Machine, producer: &str) -> CodeView {
        assert!(
            matches!(machine, Machine::X64 | Machine::A64),
            "CodeView is written for x86-64 and arm64 objects only"
        );

        CodeView {
            machine,
            producer: producer.to_string(),
            funcs: Vec::new(),
        }
    }

    /// One compiled function: its symbol, whether it is external, and its record.
    pub fn function(&mut self, sym: SymId, external: bool, record: jaic_dwarf::FuncDebug) {
        self.funcs.push((
            Symbol {
                sym,
                external,
            },
            record,
        ));
    }

    /// Describes the functions seen and the program's globals (`globals` gives a global's
    /// symbol), and writes `.debug$S` and `.debug$T` into `object`.
    ///
    /// # Errors
    /// Never today; the sink's own errors surface when it finishes.
    pub fn finish(
        self,
        program: &Program,
        globals: &dyn Fn(GlobalId) -> Option<Symbol>,
        object: &mut dyn ObjectSink<'_>,
    ) -> Result<(), String> {
        let mut w = Writer::new(program, self.machine, &self.producer);
        let mut symbols = Section::default();

        w.header(&mut symbols);

        for (place, f) in &self.funcs {
            w.function(&mut symbols, place.sym, place.external, f);
        }

        let mut data = Section::default();

        data.begin_subsection(writer::DEBUG_S_SYMBOLS);

        for g in &program.debug_globals {
            if let Some(place) = globals(g.global) {
                w.global(&mut data, place.sym, place.external, g);
            }
        }

        data.end_subsection();
        symbols.append(data);
        w.finish(object, symbols);
        Ok(())
    }
}
