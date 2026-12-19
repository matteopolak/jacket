//! `CodeView` for Windows MSVC objects: a `DebugWriter` over `jaic-codeview`.
use jaic::ir::{GlobalId, Program};
use jaic_codeview::{CodeView, Symbol};
use jaic_object::{Machine, ObjectSink, SymId};

use super::DebugWriter;

/// Writes `.debug$S` and `.debug$T`.
pub struct CodeViewWriter(CodeView);

impl CodeViewWriter {
    /// A writer for an object of `machine` (`X64` or `A64`).
    #[must_use]
    pub fn new(machine: Machine, producer: &str) -> Self {
        CodeViewWriter(CodeView::new(machine, producer))
    }
}

impl DebugWriter for CodeViewWriter {
    fn function(&mut self, sym: SymId, external: bool, record: jaic_dwarf::FuncDebug) {
        self.0.function(sym, external, record);
    }

    fn finish(
        self: Box<Self>,
        program: &Program,
        globals: &dyn Fn(GlobalId) -> Option<(SymId, bool)>,
        object: &mut dyn ObjectSink<'_>,
    ) -> Result<(), String> {
        self.0.finish(
            program,
            &|g| {
                globals(g).map(|(sym, external)| Symbol {
                    sym,
                    external,
                })
            },
            object,
        )
    }
}
