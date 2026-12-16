//! A struct's default values belong to the program even when a contextual type probe is the
//! first to build them.
use std::sync::Arc;

use crate::ir::RelocTarget;
use crate::sema::{Compiler, Options, ProgramSource, VirtualFs};
use crate::types::{StructId, TypeKind};

#[test]
fn a_procedure_default_built_during_a_probe_is_lowered_with_the_program() {
    let source = "\
Callback :: #type ();
Holder :: struct { callback: Callback = hook; padding: [8] s64; }
hook :: () {}
#assert size_of(Holder) > 0;
main :: () {}
";
    let mut options = Options::host();

    options.runtime_support = false;
    let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

    compiler
        .begin_sources(&[ProgramSource::String(source.into())])
        .unwrap();
    let holder = compiler
        .ty
        .types
        .structs
        .iter()
        .position(|s| s.name.as_str() == "Holder")
        .map(|at| StructId(at as u32))
        .expect("Holder is declared");
    let ty = compiler.ty.types.intern(TypeKind::Struct(holder));

    compiler.ed.type_probe = true;
    compiler
        .initializer_proc(ty, crate::source::Span::NONE)
        .unwrap();
    compiler.ed.type_probe = false;
    compiler.finish_program().unwrap();

    let program = &compiler.out.program;

    for global in &program.globals {
        for reloc in &global.relocs {
            if let RelocTarget::Func(id) = reloc.target {
                assert!(
                    program.funcs[id.0 as usize].is_some(),
                    "global '{}' refers to '{}', which was never lowered",
                    global.name,
                    program.func_names[id.0 as usize]
                );
            }
        }
    }
}
