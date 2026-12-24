//! Generates the table of bundled `stdlib/` and `bindings/any/` files embedded into the wasm module.
//!
//! Only `.jai` sources are bundled: a compile in the browser reads nothing else from the
//! stdlib, and the other files (binding metadata, C sources, notices) would only add size.
//! `tests/` directories hold the stdlib's own tests and fixtures; they are not part of a
//! module and are never bundled. The declarations of a library for Windows and Linux are left out
//! too: a program for WebAssembly never loads them.
//!
//! `crates/jai-wasm` compiles the compiler core `crates/jaic` and the shared language server to `wasm32-unknown-unknown`, with the full `stdlib/` embedded, so `#import "Basic"` works offline. This repository ships the module, a small JavaScript glue file (`engine.mjs`), the example workspaces and the release packaging. The playground is a page of every docs site `jacket doc` builds; `jacket doc --runtime <bundle>` uses a bundle you built instead of the released one.
//!
//! ```js
//! const engine = await createEngine(wasmBytes);
//! const result = engine.play({ "main.jai": "main :: () { print(\"hi\\n\"); }" }, "main.jai", { budget: 1_000_000 });
//! // result: { exitCode, stdout, stderr, output, rendered, diagnostics }
//! ```
//! `play` is synchronous. Run it in a Web Worker and terminate the worker to cancel. Without a `budget`, an infinite loop hangs the thread.
//!
//! ## The bundle
//!
//! `tools/browser/build_scripting_wasm.py --output <dir>` writes a bundle with these files:
//!
//! | File | Purpose |
//! | --- | --- |
//! | `jai_wasm.wasm` | Compiler, interpreter and `jai_lsp_*` language server. Its only imports are the optional `jai_host` page functions |
//! | `webgpu_host.mjs`, `webgpu_bindings.generated.mjs` | Page host functions for WebGPU and canvas input |
//! | `websocket_host.mjs` | `createWebSocketHost()` returns host functions for the WebSocket client |
//! | `engine.mjs` | `createEngine(bytes)` returns `play` and `lsp` |
//! | `jaifmt-playground.jai`, `jaifmt.wasm` | The formatter (jaifmt). The wasm64 build needs Memory64 |
//! | `build-metadata.json` | commit, toolchain, Wasm SHA-256 |
//! | `examples.json`, `<name>/**` | The examples the playground lists |
//!
//! ## What happens in a run
//!
//! 1. The first call expands the embedded stdlib. `crates/jai-wasm/build.rs` embeds the `.jai` sources, deflate-compressed into one blob that `play.rs` expands once on first use. It also links a 256 MiB shadow stack, because the compiler recurses deeply.
//! 2. `play.rs::run(files, main)` compiles and runs the program:
//!    - It builds a `VirtualFs` with the stdlib at `/stdlib/...`, the declarations of libraries at `/bindings/any/...` and user files at `/workspace/<path>`.
//!    - It uses `Options::for_program` (target WASM, `OS == .WASM`) and installs a `SandboxHost` (libc shims, in-memory files, captured output).
//!    - It returns a JSON `PlayResult`.
//!    - `PlayOptions { budget }` bounds the interpreter in steps.
//! 3. `exitCode` is null both when compilation failed and when the program hit a runtime error. The diagnostic `code` (`runtime-error`) tells them apart.
//! 4. `exit(n)` ends the run with `exitCode = n` and no diagnostic.
//! 5. **Page host functions** (`host_bridge.rs`). A `#foreign` procedure that the sandbox does not implement is offered to `host.functions[name]` through the `jai_host.call` import. `engine.mjs` provides `getentropy` itself. A promise result suspends the module through JSPI (`playAsync`).
//! 6. **Standard input.** The sandbox never waits. The browser host (`PlayHost`) flushes output and calls the page function `jai_stdin_read(buffer, capacity)`, a promise that settles with the byte count (0 is Ctrl+D). Without that function or JSPI, input is closed.
//!
//! `play_exports.rs` is the ABI (`jai_play_reset`, `jai_play_input`, `jai_play_run`, ...) that `engine.mjs` wraps. A text crosses in one copy: the host reserves room with `jai_play_input` and writes into it, and reads results from the address `jai_play_output_ptr` gives. Files are strings or `Uint8Array`s.
//!
//! ## What a program can do in the sandbox
//!
//! - **Crashes.** Panics abort on wasm32, so a compiler bug traps the instance. `engine.mjs::play` throws `The compiler crashed: <message>` with `compilerCrashed = true`. Recreate the engine.
//! - **Clock.** `current_time_consensus` reads the page's clock. `#cycle_counter` counts calls, and the steady clock is virtual (`SandboxHost`, +1 microsecond per reading). Sleeps never block.
//! - **Foreign procedures.** Other native `#foreign` symbols fail with ``foreign procedure `x` is not available here``.
//! - **Files.** Reads see `/workspace` (the cwd) and `/stdlib`. Writes go to an in-memory overlay (`/tmp` exists) that lasts one `play`.
//! - **Assets.** Example assets (`.png`, at most 256 KiB) are not sources. The program fetches them with `load_asset` when the page creates the engine with `assets: { base: "<name>/" }`.
//! - **Threads.** They take turns on one host thread. A busy wait must poll (atomic read, `pause`, `sched_yield`).
//!
//! ## Examples
//!
//! Every folder of `examples/` is a small standalone workspace: `main.jai`, usually a `README.md`, more `.jai` files and an optional `assets/`. Names are kebab-case. `examples/jacket.toml` is shared, and the bundle copies it into each.
//!
//! Each example has a case in `tests/corpus/examples.json`. With `bundle: true` it is listed in the bundle with its `title` and `summary`. Examples that cannot run in a browser (`http`, `foreign-libraries`, windowed WebGPU) have no `bundle` and still run natively in `tools/differential/jaic_sweep.py examples`.
//!
//! To add one:
//!
//! 1. Create `examples/<name>/main.jai`.
//! 2. Add a row to `PROGRAMS` in `crates/jaic-cli/tests/examples.rs`.
//! 3. Add a case to `tests/corpus/examples.json`: `stdout_contains`, and for the browser also `bundle: true`, `title`, `summary` and `args: ["-os", "wasm"]`.
//!
//! Keep these in mind:
//!
//! - A workspace may `#load` a file from another example. `raymarch-gpu` loads its own `scene.jai`, which `webgpu-raymarch` shares. Staging copies the loaded file with it.
//! - All files of a workspace share one global scope, so helper names must be distinct (`scale` collides with `Math`'s).
//! - A section that shows a failure sits behind a constant that the reader flips (`BREAK_ON_PURPOSE`), so the default run stays green.
//! - Keep it browser-safe (no processes, sockets, windows or native libraries) and short-running, because auto-run reruns on every edit. Run `jaic jaifmt/main.jai -interp -- --check "$PWD/examples"`.
//! - `builder_to_string`, `NewArray` and `String` helpers take no allocator. Wrap them in `push_allocator(temp)`.
//!
//! ## Building and checking the bundle
//!
//! ```sh
//! rustup target add wasm32-unknown-unknown   # on the toolchain pinned in rust-toolchain.toml
//! python3 tools/browser/build_scripting_wasm.py --release --output target/scripting-runtime
//! node tools/browser/check_scripting_wasm.ts target/scripting-runtime/jai_wasm.wasm
//! node tools/browser/check_jaifmt_wasm.ts engine target/scripting-runtime
//! node tools/browser/check_playground_stdlib.ts target/scripting-runtime
//! ```
//! The build is offline, locked and non-incremental, and needs 2 GiB free. `--jaic <native jaic>` also builds `jaifmt.wasm`. A release module over 24 MiB fails (`MAX_RELEASE_WASM_BYTES`).
//!
//! To try a build, run `jacket doc --runtime <bundle dir> --out <site>` and serve `<site>` with `python3 tools/dev/doc_serve.py --directory <site>`. The playground is at `<site>/playground`. The native test is `cargo nextest run -p jai-wasm play`.
//!
//! `check_playground_stdlib.ts` runs every stdlib and regression test through `engine.play` with a fresh instance. A test that needs something the browser lacks skips that part with a runtime `if OS == .WASM`. A test with nothing left to run lists the modes in `unsupported_modes` in a `// test.unsupported_modes: [...]` line at the end of its file. `PLAYGROUND_VERBOSE=1` prints one test's output.
//!
//! Other commands:
//!
//! - `cargo build -p jai-wasm --release --target wasm32-unknown-unknown`, or the build script. `--target-dir` or `CARGO_TARGET_DIR` selects the build directory.
//! - Tests: `python3 tools/run_tests.py -p 'test_*.py'` and `node --test tools/browser/test_*.ts`.
//! - `tests/corpus/examples.json` keys: `id`, `directory`, `main`, `title`, `summary`, `args`, `budget`, `bundle`, `mode`, `exit_code`, `stdout_contains`, `stdout_excludes`.
//!
//! ## Browser releases
//!
//! `tools/browser/package_browser_release.py` turns one clean commit into a relocatable bundle with a SHA-256 inventory.
//!
//! ```sh
//! python3 tools/browser/package_browser_release.py --output target/browser-release --jaic target/debug/jaic
//! ```
//! 1. The checkout must be clean, the pinned Rust an exact stable version (a pinned nightly must be at least 14 days old), and dependencies must pass `tools/ci/check_dependency_age.py`.
//! 2. The script stages `build_scripting_wasm.py --release` output with a relocatable `build-metadata.json`. Only `.wasm`, `.mjs`, `.jai`, `.json`, `.md`, `.toml` (and `.png` assets) are accepted. At most 160 files, 64 MiB each and 128 MiB total.
//! 3. `node tools/browser/check_browser_release.ts <stage>` runs the staged engine through the exact inventory, every example, execution probes, formatting, the language server and `check_playground_stdlib.ts`. Any failure publishes nothing.
//! 4. The ZIP has fixed timestamps, so identical inputs give identical bytes. It ships with `jai-playground.manifest.json`.
//! 5. The ZIP also carries `LICENSE.txt`, `LICENSE-EXCEPTION.txt`, `THIRD_PARTY.md` and `THIRD_PARTY_RUST.txt`, the license texts of the Rust crates compiled into `jai_wasm.wasm`.
//!
//! `.github/workflows/browser-release.yml` verifies the browser compiler bundle on release tags and, by manual dispatch, for one commit.
//!
//! ## Requirements
//!
//! `jaic` (no external crates) and `jai-language-server`. The bundle needs no `SharedArrayBuffer`, so any static host works. Tooling needs Python 3.11+, Node 24 (Memory64) and the pinned Rust toolchain with `wasm32-unknown-unknown`. There are no npm dependencies.
// A build script reads cargo's variables, and cannot depend on the crate that declares the
// tools' own (`jacket_config::env`); `JAIC_STDLIB` below is declared there.
#![allow(clippy::disallowed_methods)]
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn collect(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .filter_map(Result::ok)
        .collect();

    entries.sort_by_key(std::fs::DirEntry::file_name);

    for entry in entries {
        let path = entry.path();

        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }

        if path.is_dir() {
            if entry.file_name() == "tests" {
                continue;
            }

            collect(&path, root, out);
        } else if path.is_file() && path.extension().is_some_and(|e| e == "jai") {
            out.push(path.strip_prefix(root).unwrap().to_path_buf());
        }
    }
}

/// Whether `path`, below `bindings/any`, holds what a library declares only for Windows or Linux.
/// Its module loads the file behind `#if OS`. `macos.jai` stays: it also serves every other system.
fn is_for_another_system(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name == "windows.jai" || name == "linux.jai")
}

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());

    println!("cargo:rerun-if-changed=build.rs");
    // The sources are compressed into one blob (the stdlib is most of the module otherwise) and
    // expanded once at startup; `INDEX` lists each file's span in the expanded text.
    let mut code = String::from(
        "#[allow(clippy::unreadable_literal)]\npub static INDEX: &[(&str, usize, usize)] = &[\n",
    );

    // Bootstrap support is part of stdlib, so these files are sufficient for every host.
    println!("cargo:rerun-if-env-changed=JAIC_STDLIB");
    let source = std::env::var_os("JAIC_STDLIB")
        .map_or_else(|| manifest.join("../../stdlib"), PathBuf::from);

    let stdlib = source.canonicalize().expect("standard-library source tree");
    // The declarations of libraries that its modules import, which jaic finds beside it.
    let bindings = stdlib.with_file_name("bindings").join("any");
    let mut text = Vec::new();

    for (root, folder) in [(stdlib, "stdlib"), (bindings, "bindings/any")] {
        println!("cargo:rerun-if-changed={}", root.display());
        let mut files = Vec::new();

        collect(&root, &root, &mut files);

        if folder == "bindings/any" {
            files.retain(|path| !is_for_another_system(path));
        }

        for relative in &files {
            let name = format!("{folder}/{}", jacket_config::slashed(relative));
            let absolute = root.join(relative);

            println!("cargo:rerun-if-changed={}", absolute.display());
            let bytes = std::fs::read(&absolute).unwrap();
            let _ = writeln!(code, "    ({name:?}, {}, {}),", text.len(), bytes.len());

            text.extend_from_slice(&bytes);
        }
    }

    code.push_str("];\n");
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    std::fs::write(
        out_dir.join("stdlib.deflate"),
        miniz_oxide::deflate::compress_to_vec(&text, 10),
    )
    .unwrap();
    let _ = writeln!(
        code,
        "pub static COMPRESSED: &[u8] = include_bytes!({:?});",
        out_dir.join("stdlib.deflate").to_string_lossy()
    );

    std::fs::write(out_dir.join("stdlib_files.rs"), code).unwrap();

    // cargo-fuzz builds this crate as a dependency of the fuzz harness (`--cfg fuzzing`); the
    // unused cdylib then references libFuzzer's coverage hooks, which only the fuzz binaries
    // define. Linux shared objects may leave them undefined; macOS needs to be told.
    if std::env::var_os("CARGO_CFG_FUZZING").is_some()
        && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos")
    {
        println!("cargo:rustc-link-arg-cdylib=-Wl,-undefined,dynamic_lookup");
    }

    // The compiler recurses deeply; the default 1 MiB wasm shadow stack is too small.
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        println!("cargo:rustc-link-arg-cdylib=-zstack-size=268435456");
    }
}
