//! Standard library procedure bodies are parsed when first used, the program's own at once.
use std::rc::Rc;

use jaic::ast::ExprKind;
use jaic::sema::procs::BodyState;
use jaic::sema::scope::EntityKind;
use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

fn compile(program: &str) -> Compiler {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut compiler = Compiler::new(options, Rc::new(NativeFs));

    compiler
        .ct
        .interp
        .set_host(Box::new(jaic::interp::SandboxHost::default()));
    compiler
        .compile_sources(&[ProgramSource::String(program.into())])
        .unwrap_or_else(|error| panic!("{}", error.render(&compiler.src.sources)));
    compiler
}

#[test]
fn only_the_library_bodies_a_program_uses_are_parsed() {
    let compiler = compile(
        "#import \"Basic\";\nunused :: () { x := 1; }\nmain :: () { print(\"%\\n\", 1); }\n",
    );
    let stdlib = test_support::repo::stdlib();
    let mut unparsed = Vec::new();
    let mut parsed = Vec::new();

    for entity in &compiler.ns.entities {
        let EntityKind::Decl {
            decl, ..
        } = &entity.kind
        else {
            continue;
        };
        let Some(ExprKind::Proc(lit)) = decl.value.as_ref().map(|v| &v.kind) else {
            continue;
        };

        if !lit.has_body() {
            continue;
        }

        let path = compiler.src.sources.get(entity.span.file).path.to_path();
        let name = entity.name.as_str();

        if !path.starts_with(&stdlib) {
            assert!(!lit.body_pending(), "{name} is the program's own");
        } else if lit.body_pending() {
            unparsed.push(name);
        } else {
            parsed.push(name);
        }
    }

    for (_, p) in compiler.pr.iter() {
        if p.body_state == BodyState::Done {
            assert!(!p.lit.body_pending(), "{} was lowered", p.name.as_str());
        }
    }

    assert!(parsed.contains(&"print"), "a called procedure is parsed");
    assert!(
        unparsed.contains(&"bits_of"),
        "soft-numbers is loaded and unused on the host"
    );
    assert!(
        unparsed.len() > 2 * parsed.len(),
        "{} library bodies parsed, {} not",
        parsed.len(),
        unparsed.len()
    );
}
