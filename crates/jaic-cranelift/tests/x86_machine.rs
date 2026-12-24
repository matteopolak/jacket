//! Cranelift leaves `#asm` blocks to LLVM: it reports them as unsupported, at their function.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::TempDir;

fn program(source: &str) -> Compiler {
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    let mut fs = VirtualFs::default();

    // Failed checks name their source file, so the program comes from one.
    fs.insert("/app/main.jai", source.as_bytes());
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    c
}

#[test]
fn a_block_is_unsupported_and_says_where() {
    for source in [
        include_str!("../../../tests/compiler/semantics/cpuid.jai"),
        include_str!("../../../tests/compiler/semantics/x86-machine.jai"),
    ] {
        let c = program(source);
        let dir = TempDir::new("cranelift-asm");
        let error = jaic_cranelift::emit_objects(
            &mut c.out.program.clone(),
            &jaic_native::Options {
                target: Some("x86_64-unknown-linux-gnu".parse().unwrap()),
                ..Default::default()
            },
            &dir.join("asm.o"),
        )
        .expect_err("Cranelift has no `#asm`");

        assert!(
            matches!(
                error,
                jaic_cranelift::Error::Unsupported {
                    place: Some(_),
                    ..
                }
            ),
            "{error}"
        );
        assert!(error.to_string().contains("`#asm` block"), "{error}");
    }
}
