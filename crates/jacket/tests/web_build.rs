//! `jacket build --target web` writes the module and the page that runs it: a WebAssembly module
//! built for the web target, the loader and the JavaScript it imports, and the project's `assets/`.
//! Nothing here runs the page; the engine's `tools/web_smoke.mjs` does that in a browser.
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

fn jacket(root: &Path, args: &[&str]) -> (bool, String) {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let out = Command::new(jacket)
        .args(args)
        .current_dir(root)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .output()
        .unwrap();

    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn project(name: &str) -> TempDir {
    let root = TempDir::new(name);

    std::fs::write(
        root.join("jacket.toml"),
        "[package]\nname = \"toy\"\n[project]\nentry = [\"main.jai\"]\n",
    )
    .unwrap();
    // Only a web program gets past the assertion, and the web target is a wasm one.
    std::fs::write(
        root.join("main.jai"),
        "#import \"Basic\";\n#assert OS == .WASM, \"not a web program\";\nmain :: () { print(\"hi\\n\"); }\n",
    )
    .unwrap();
    std::fs::create_dir(root.join("assets")).unwrap();
    std::fs::write(root.join("assets").join("data.txt"), "data").unwrap();
    root
}

#[test]
fn check_builds_the_program_for_the_web_target() {
    let root = project("web-check");
    let (ok, text) = jacket(&root, &["check"]);

    assert!(!ok && text.contains("not a web program"), "{text}");

    let (ok, text) = jacket(&root, &["check", "--target", "web"]);

    assert!(ok, "{text}");
}

#[test]
fn build_writes_the_module_the_page_and_the_assets() {
    if !toolchain::buildable("wasm32-unknown-web") {
        return;
    }

    let root = project("web-build");
    let (ok, text) = jacket(&root, &["build", "--target", "web"]);

    assert!(ok, "{text}");

    let out = root.join("target/out/web/debug");
    let module = std::fs::read(out.join("toy.wasm")).unwrap();

    assert_eq!(&module[..4], b"\0asm");
    assert!(!memory64(&module), "--target web builds a 32-bit module");

    let page = std::fs::read_to_string(out.join("index.html")).unwrap();

    assert!(page.contains("data-wasm=\"toy.wasm\"") && page.contains("<title>toy</title>"));

    for file in [
        "loader.mjs",
        "aot_host.mjs",
        "wasi_host.mjs",
        "webgpu_host.mjs",
        "audio_host.mjs",
    ] {
        assert!(out.join(file).is_file(), "{file}");
    }

    assert_eq!(
        std::fs::read_to_string(out.join("assets/data.txt")).unwrap(),
        "data"
    );

    // A second build replaces the assets with the project's current ones.
    std::fs::remove_file(root.join("assets/data.txt")).unwrap();
    std::fs::write(root.join("assets/more.txt"), "more").unwrap();

    let (ok, text) = jacket(&root, &["build", "--target", "web"]);

    assert!(ok, "{text}");
    assert!(!out.join("assets/data.txt").exists() && out.join("assets/more.txt").is_file());
}

/// Whether the module's memory is a Memory64 one: bit 2 of the flags of the first memory in the memory
/// section (id 5).
fn memory64(wasm: &[u8]) -> bool {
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

    let mut at = 8;

    while at < wasm.len() {
        let id = wasm[at];

        at += 1;

        let size = leb(wasm, &mut at);

        if id == 5 {
            leb(wasm, &mut at);

            return wasm[at] & 0x04 != 0;
        }

        at += size;
    }

    false
}

#[test]
fn web64_builds_a_memory64_module() {
    if !toolchain::buildable("wasm64-unknown-web") {
        return;
    }

    let root = project("web64-build");
    let (ok, text) = jacket(&root, &["build", "--target", "web64"]);

    assert!(ok, "{text}");

    let module = std::fs::read(root.join("target/out/web/debug/toy.wasm")).unwrap();

    assert!(memory64(&module), "--target web64 builds a Memory64 module");

    let (ok, text) = jacket(&root, &["check", "--target", "web64"]);

    assert!(ok, "{text}");
}
