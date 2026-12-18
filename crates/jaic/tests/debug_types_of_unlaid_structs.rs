//! A struct a variable's type names but no code needed the size of is laid out when debug
//! information describes it, and that runs its `#modify`, whose helper only compile-time code
//! reaches. The helper must still be there then, and the compile must finish.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;

use jaic::sema::{Compiler, Options, VirtualFs};

const PRELUDE: &str = "Allocator :: struct { proc: *void; data: *void; }
Source_Code_Location :: struct { fully_pathed_filename: string; line_number: s64; character_number: s64; }";

const MAIN: &str = "
valid_width :: (n: int) -> bool { return n == 2; }

Inner :: struct (N: int) #modify {
    return valid_width(N);
} {
    value: [N] s32;
}

Item :: struct (N: int) {
    inner: Inner(N);
}

Holder :: struct (N: int) {
    items: [] Item(N);
}

main :: () #program_export {
    holder: Holder(2);
}
";

fn prepare() -> Result<usize, String> {
    let mut fs = VirtualFs::default();

    fs.insert("/prelude.jai", PRELUDE.as_bytes());
    fs.insert("/main.jai", MAIN.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    options.debug_info = true;
    options.preload = Some(Path::new("/prelude.jai").to_path_buf());

    let mut compiler = Compiler::new(options, Arc::new(fs));

    compiler
        .compile_program(Path::new("/main.jai"))
        .map_err(|e| e.render(&compiler.src.sources))?;
    compiler
        .prepare_compiled_output()
        .map_err(|e| e.render(&compiler.src.sources))?;

    let program = &compiler.out.program;

    // Code made while the types were described is compile-time code: what is left calls only
    // what is left.
    for func in program.funcs.iter().flatten() {
        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let jaic::ir::Inst::Call(call) = inst
                && let jaic::ir::Callee::Func(callee) = call.callee
                && program.funcs[callee.0 as usize].is_none()
            {
                return Err(format!("`{}` calls a dropped function", func.name));
            }
        }
    }

    Ok(program
        .debug_types
        .values()
        .filter(|t| t.name.starts_with("Inner"))
        .count())
}

#[test]
fn a_struct_only_debug_information_lays_out_runs_its_modify() {
    let (done, finished) = mpsc::channel();

    // A compile that waits for a body forever is the failure; the thread is left behind.
    std::thread::spawn(move || {
        let _ = done.send(prepare());
    });

    let described = finished
        .recv_timeout(Duration::from_secs(120))
        .expect("the compile did not finish");

    assert_eq!(described, Ok(1));
}
