//! Debug-info writers: `dwarf` (part D1) and the `CodeView` one (part D2, `crates/jaic-codeview`).
pub mod codeview;
pub mod dwarf;

use jaic::ir::{GlobalId, Program};
use jaic::target::{Target, TargetAbi, TargetCpu};
use jaic_object::{Machine, ObjectSink, SymId};

use crate::Error;

/// Collects what the debug sections need as functions are compiled, then writes them.
pub trait DebugWriter {
    /// One compiled function. `record` is `jaic_dwarf::FuncDebug`: `SrcLoc` table, code ranges with
    /// their `SrcLoc`, each variable's frame-pointer offset and whether that holds its address,
    /// code size, frame size.
    fn function(&mut self, sym: SymId, external: bool, record: jaic_dwarf::FuncDebug);

    /// Describes the functions seen and the program's globals, and writes the sections into `object`.
    /// `globals` gives a global's symbol and whether it is visible outside the object, or `None`
    /// for one with no symbol.
    ///
    /// # Errors
    /// What the sections could not say.
    fn finish(
        self: Box<Self>,
        program: &Program,
        globals: &dyn Fn(GlobalId) -> Option<(SymId, bool)>,
        object: &mut dyn ObjectSink<'_>,
    ) -> Result<(), String>;
}

/// The writer for `target`: `CodeView` for Windows MSVC, DWARF otherwise.
///
/// The writer may assume ranges are in address order and cover only code of that function, and
/// that a variable's offset is valid from `prologue_len` to the end. The backend may assume the
/// writer reads nothing of a `Func` body (bodies are released before `finish`).
///
/// # Errors
/// [`Error::Unsupported`] for a target with no calling-convention family. Windows MSVC gets
/// `CodeView`, every other target DWARF.
pub fn debug_writer(target: Target, producer: &str) -> Result<Box<dyn DebugWriter>, Error> {
    if target.os == jaic::target::TargetOs::Windows && target.abi == TargetAbi::Msvc {
        let machine = match target.cpu {
            TargetCpu::X64 => Machine::X64,
            TargetCpu::Arm64 => Machine::A64,
            _ => {
                return Err(Error::Unsupported {
                    rule: crate::check::Rule::Target,
                    what: "CodeView for this CPU".into(),
                    place: None,
                });
            }
        };

        return Ok(Box::new(codeview::CodeViewWriter::new(machine, producer)));
    }

    dwarf::writer_for(target, producer)
}
