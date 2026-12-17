//! Declaration discovery and configuration phase controls.
//!
//! Ours: jaic's own representations, checks and compile pipeline
use jaic::sema::Compiler;
use test_support::compiler::compile_virtual;

fn check(files: &[(&str, &str)]) -> Result<Compiler, String> {
    let prelude = "Operating_System_Tag :: enum u32 { WINDOWS; LINUX; MACOS; WASM; } CPU_Tag :: enum u32 { X64; ARM64; CUSTOM; }";
    let mut files = files.to_vec();

    files.push(("/prelude.jai", prelude));
    let (compiler, result) = compile_virtual(&files, "/main.jai", |options| {
        options.preload = Some("/prelude.jai".into());
        options.import_paths = vec!["/lib".into()];
    });

    result
        .map_err(|error| error.render(&compiler.src.sources))
        .map(|()| compiler)
}

#[test]
fn static_switch_load_precedes_defaulted_global_using_context_layout() {
    check(&[
        ("/main.jai", "#import \"Backend\"; main :: () {context.marker=9;}"),
        ("/lib/Backend/module.jai", "#load \"settings.jai\"; #if OS == {case .WINDOWS; #load \"context.jai\"; case .LINUX; #load \"context.jai\"; case .MACOS; #load \"context.jai\"; case; #load \"wrong.jai\";}"),
        ("/lib/Backend/settings.jai", "Settings :: struct {label:=\"default\"; count:=3;} #scope_module using settings:Settings;"),
        ("/lib/Backend/context.jai", "#add_context marker:int;"),
        ("/lib/Backend/wrong.jai", "#assert false;"),
    ]).unwrap();
}
