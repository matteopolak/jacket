//! Everything this backend refuses is found before any function is compiled, while the program is
//! whole for LLVM: lowering then has nothing left to refuse, so each function's body can be freed
//! as soon as it is compiled.
use std::sync::Arc;

use jaic::ir::{CallInst, Callee, Conv, Inst, Sig};
use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::TargetCpu;
use test_support::TempDir;

/// A program whose `main` is the only function with a body.
fn program() -> Compiler {
    let mut options = Options::host();

    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    let mut fs = VirtualFs::default();

    fs.insert(
        "/app/main.jai",
        "main :: () { x := 1; x += 2; }\n".as_bytes(),
    );
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(e) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.collect_debug_types();
    c
}

#[test]
fn an_unknown_llvm_intrinsic_is_refused_before_lowering() {
    for target in ["x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"] {
        let mut c = program();
        let program = &mut c.out.program;
        let foreign = program.add_foreign(jaic::ir::Foreign {
            symbol: "llvm.jaic.not.an.intrinsic".into(),
            library: None,
            sig: c_sig(),
            is_data: false,
        });
        let func = program
            .funcs
            .iter_mut()
            .flatten()
            .find(|f| !f.blocks.is_empty())
            .expect("a function with a body");

        func.blocks[0].insts.push(Inst::Call(Box::new(CallInst {
            results: Vec::new(),
            callee: Callee::Foreign(foreign),
            args: Vec::new(),
            hint: jaic::ir::InlineHint::default(),
        })));

        let dir = TempDir::new("direct-refusals");
        let options = jaic_native::Options {
            target: Some(target.parse().unwrap()),
            ..Default::default()
        };
        let error = jaic_direct::emit_objects(program, &options, &dir.join("main.o"))
            .expect_err("the program is refused");

        assert!(
            matches!(&error, jaic_direct::Error::Unsupported { what, .. } if what.contains("llvm.jaic.not.an.intrinsic")),
            "{target}: {error}"
        );
        assert!(
            program.funcs.iter().flatten().any(|f| !f.blocks.is_empty()),
            "{target}: the program lost its bodies"
        );
    }
}

fn c_sig() -> Sig {
    Sig {
        params: Vec::new(),
        returns: Vec::new(),
        conv: Conv::C,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}
