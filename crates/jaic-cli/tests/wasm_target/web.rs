//! `-target wasm32-unknown-web`: a program a web page runs. It is a WASI command except that the
//! page answers the host procedures a WASI command stubs, so they are imports. Needs `wasm-ld`
//! only; nothing here runs the module, so no node is needed (except on CI, where a missing
//! linker fails, as for the other wasm tests).
use std::path::Path;

use test_support::{TempDir, toolchain};

/// The import section's `module.name` pairs, in the module's order. Reads the binary directly,
/// so a Memory64 module needs no runtime that supports it.
fn imports(wasm: &[u8]) -> Vec<String> {
    fn leb(bytes: &[u8], at: &mut usize) -> usize {
        let (mut value, mut shift) = (0, 0);

        loop {
            let byte = bytes[*at];

            *at += 1;
            value |= usize::from(byte & 0x7f) << shift;
            shift += 7;

            if byte & 0x80 == 0 {
                return value;
            }
        }
    }

    fn name(bytes: &[u8], at: &mut usize) -> String {
        let length = leb(bytes, at);
        let text = String::from_utf8_lossy(&bytes[*at..*at + length]).into_owned();

        *at += length;
        text
    }

    fn limits(bytes: &[u8], at: &mut usize) {
        let flags = leb(bytes, at);

        leb(bytes, at);

        if flags & 1 != 0 {
            leb(bytes, at);
        }
    }

    let mut at = 8;

    while at < wasm.len() {
        let id = wasm[at];

        at += 1;

        let size = leb(wasm, &mut at);
        let end = at + size;

        if id != 2 {
            at = end;
            continue;
        }

        let mut found = Vec::new();

        for _ in 0..leb(wasm, &mut at) {
            let module = name(wasm, &mut at);
            let field = name(wasm, &mut at);
            let kind = wasm[at];

            at += 1;

            match kind {
                0 => {
                    leb(wasm, &mut at);
                }
                1 => {
                    at += 1;
                    limits(wasm, &mut at);
                }
                2 => limits(wasm, &mut at),
                _ => at += 2,
            }

            found.push(format!("{module}.{field}"));
        }

        return found;
    }

    Vec::new()
}

/// Builds `source` for `triple` and returns the module's imports; `None` (skipped) when there is no
/// wasm linker and the host is not CI.
fn build(dir: &Path, triple: &str) -> Option<Vec<String>> {
    build_with(dir, triple, &[])
}

/// [`build`] with `flags` too.
fn build_with(dir: &Path, triple: &str, flags: &[&str]) -> Option<Vec<String>> {
    if !toolchain::buildable(triple) {
        return None;
    }

    let module = dir.join("program.wasm");
    let output = test_support::jaic!()
        .current_dir(dir)
        .args(["program.jai", "-target", triple])
        .args(flags)
        .arg("-exe")
        .arg(&module)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{triple}: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    Some(imports(&std::fs::read(module).unwrap()))
}

/// The page, not the runtime, answers `jai_host_provides` and the asset calls of a web program, so
/// the module imports them. A WASI command defines them itself (they say the page is absent), so it
/// imports nothing but WASI.
#[test]
fn a_web_program_imports_the_page_procedures_a_wasi_command_stubs() {
    page_procedures_are_imported(&[]);
}

/// The same with `-backend direct`, whose objects make every foreign procedure the program does
/// not define an `env` import, as LLVM's do (left undefined, wasm-ld refuses them).
#[test]
fn a_web_program_imports_the_page_procedures_with_direct() {
    page_procedures_are_imported(&["-backend", "direct"]);
}

fn page_procedures_are_imported(flags: &[&str]) {
    let dir = TempDir::new("wasm-web");

    std::fs::write(
        dir.join("program.jai"),
        r#"#import "Basic";
#import "Extensions/Assets";
main :: () {
    bytes, ok := load_asset("data.bin");
    print("% %\n", bytes.count, ok);
}
"#,
    )
    .unwrap();

    for triple in ["wasm32-unknown-web", "wasm64-unknown-web"] {
        let Some(web) = build_with(&dir, triple, flags) else {
            return;
        };

        for page in ["env.jai_host_provides", "env.jai_asset_fetch"] {
            assert!(web.iter().any(|i| i == page), "{triple}: {web:?}");
        }

        assert!(
            web.iter().any(|i| i.starts_with("wasi_snapshot_preview1.")),
            "{triple}: {web:?}"
        );
    }

    let Some(wasi) = build_with(&dir, "wasm32-wasi", flags) else {
        return;
    };

    assert!(
        wasi.iter().all(|i| !i.starts_with("env.")),
        "a WASI command imports only WASI: {wasi:?}"
    );
}

/// The WebGPU bindings are read for the target's pointer width (`generated.jai` checks every struct's layout with
/// `#assert`s), so a program that uses them builds for both widths, and its `WGPUStringView` is two pointers wide.
#[test]
fn a_web_program_builds_with_the_webgpu_bindings_at_either_pointer_width() {
    let dir = TempDir::new("wasm-web-gpu");

    std::fs::write(
        dir.join("program.jai"),
        r#"#import "Basic";
#import "Extensions/WebGPU";
main :: () {
    // The header's size_t and its pointers are the same width.
    #assert size_of(Native_Size) == size_of(*void);
    #assert size_of(WGPUStringView) == 2 * size_of(*void);
    view := to_string_view("compute");
    instance := wgpuCreateInstance(null);
    print("% %\n", view.length, instance != null);
}
"#,
    )
    .unwrap();

    for triple in ["wasm32-unknown-web", "wasm64-unknown-web"] {
        let Some(web) = build(&dir, triple) else {
            return;
        };

        assert!(
            web.iter().any(|i| i == "libwgpu_native.wgpuCreateInstance"),
            "{triple}: {web:?}"
        );
    }
}

/// A workspace a metaprogram creates builds for the command line's `-target`, as the program the
/// command names would: it reports the triple and gets the target's runtime, so it links.
#[test]
fn a_workspace_a_metaprogram_creates_inherits_the_explicit_target() {
    let triple = "wasm32-unknown-web";

    if !toolchain::buildable(triple) {
        return;
    }

    let dir = TempDir::new("wasm-web-workspace");

    std::fs::write(
        dir.join("build.jai"),
        r#"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    assert(options.llvm_options.target_system_triple == "wasm32-unknown-web");
    options.output_executable_name = "program";
    set_build_options(options, w);
    add_build_file("program.jai", w);
}
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("program.jai"),
        "#import \"Basic\";\n#import \"Math\";\nmain :: () { print(\"%\\n\", sin(1.0)); }\n",
    )
    .unwrap();

    let output = test_support::jaic!()
        .current_dir(dir.path())
        .args(["build.jai", "-target", triple])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir.join("program.wasm").is_file());
}
