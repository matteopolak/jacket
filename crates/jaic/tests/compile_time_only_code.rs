//! Code and data that only compile-time code uses are not part of the compiled output.
use std::{path::Path, rc::Rc};

use jaic::sema::{Compiler, Options, VirtualFs};

const PRELUDE: &str = "Allocator :: struct { proc: *void; data: *void; }
Source_Code_Location :: struct { fully_pathed_filename: string; line_number: s64; character_number: s64; }";

/// Compile `main` and prepare its output, as writing an executable does.
fn prepared(main: &str) -> Compiler {
    let mut fs = VirtualFs::default();

    fs.insert("/prelude.jai", PRELUDE.as_bytes());
    fs.insert("/main.jai", main.as_bytes());
    let mut options = Options::host();

    options.runtime_support = false;
    options.preload = Some(Path::new("/prelude.jai").to_path_buf());
    let mut compiler = Compiler::new(options, Rc::new(fs));

    compiler
        .compile_program(Path::new("/main.jai"))
        .map_err(|e| e.render(&compiler.src.sources))
        .unwrap();
    compiler
        .prepare_compiled_output()
        .map_err(|e| e.render(&compiler.src.sources))
        .unwrap();
    compiler
}

fn lowered(compiler: &Compiler, name: &str) -> bool {
    let program = &compiler.out.program;

    program
        .funcs
        .iter()
        .zip(&program.func_names)
        .any(|(f, n)| f.is_some() && n == name)
}

fn global_size(compiler: &Compiler, name: &str) -> u64 {
    let globals = &compiler.out.program.globals;

    globals
        .iter()
        .find(|g| g.name.starts_with(name))
        .unwrap_or_else(|| panic!("no global `{name}`"))
        .size
}

#[test]
fn what_only_a_run_uses_is_dropped_and_what_main_uses_stays() {
    let compiler = prepared(
        "table: [4096] s64;
        counter: [8] s64;
        fill :: () -> s64 { table[3] = 7; return table[3]; }
        helper :: (x: s64) -> s64 { counter[1] += x; return counter[1]; }
        CONSTANT :: #run fill();
        main :: () #program_export { helper(CONSTANT); }",
    );

    assert!(lowered(&compiler, "main"));
    assert!(lowered(&compiler, "helper"));
    assert!(!lowered(&compiler, "fill"), "a procedure only `#run` calls");
    assert_eq!(global_size(&compiler, "table"), 0);
    assert_eq!(global_size(&compiler, "counter"), 64);
}
