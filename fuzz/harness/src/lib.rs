//! Fuzz harnesses for the compiler, shared by the libFuzzer targets in `fuzz/fuzz_targets/` and
//! the regression replay test (`tests/regressions.rs`).
//!
//! Every function takes raw fuzzer bytes and must return normally for every input: compile
//! errors are diagnostics, never panics. The harnesses call the library entry points directly
//! (there is no `catch_unwind` anywhere on these paths), so a panic reaches libFuzzer as a crash.
//!
//! Anything that executes Jai code (`#run`, `main`) goes through the playground's sandbox: the
//! bundled stdlib in a virtual file system, the `SandboxHost` libc (no dynamic linker, no real
//! files, network or clock) and an interpreter step budget, so an input cannot do I/O or loop
//! forever.
// The import-library reader of `-interp`, which has no dependency outside std: compiled here as
// `crates/jaic/tests/windows_imports.rs` compiles it, so it is fuzzed on every host.
#[allow(dead_code, reason = "only `archive` and what it returns are fuzzed")]
#[path = "../../../crates/jaic/src/interp/native/windows_imports.rs"]
mod coff_imports;
mod asm_labels;
mod codec;
mod codeview;
mod coverage;
mod dap;
mod deb;
mod direct_alloc;
mod doc_diagnostic;
pub mod generate;
pub mod introspection;
mod jacket_config;
mod jacket_dep;
mod jaifmt;
mod jailint_fix;
mod lsp_edits;
mod lsp_incremental;
mod lsp_typing;
mod lsp_workspace;
mod metaprogram;
mod object_write;
mod program_memory;
mod windows_imports;

pub use asm_labels::asm_labels;
pub use codec::codec;
pub use codeview::codeview;
pub use direct_alloc::direct_alloc;
pub use coverage::coverage;
pub use dap::dap;
pub use deb::deb;
pub use doc_diagnostic::doc_diagnostic;
pub use introspection::introspection;
pub use jacket_config::jacket_config;
pub use object_write::object_write;
pub use jacket_dep::jacket_dep;
pub use windows_imports::windows_imports;

/// Whether `JAI_FUZZ_VERBOSE` asks the harness to print what it checks.
pub fn verbose() -> bool {
    ::jacket_config::env::FUZZ_VERBOSE.is_set()
}
use std::collections::BTreeMap;

use jai_language_server::{DocumentUri, Environment, Limits, Position, Session, TextChange};
use jai_wasm::play::{PlayOptions, run_with};
use jaic::source::FileId;

/// The playground's language server environment: the bundled stdlib and no files of its own.
/// Every input shares one, as the sessions of a server do, so the library's files are copied into
/// it once and not for each input.
fn lsp_environment() -> Environment {
    static SHARED: std::sync::OnceLock<Environment> = std::sync::OnceLock::new();

    SHARED
        .get_or_init(|| jai_wasm::lsp_environment(&BTreeMap::new()))
        .clone()
}
pub use jaifmt::jaifmt;
pub use jailint_fix::jailint_fix;
pub use lsp_edits::lsp_edits;
pub use lsp_incremental::lsp_incremental;
pub use lsp_typing::lsp_typing;
pub use lsp_workspace::lsp_workspace;
pub use program_memory::program_memory;

/// Interpreter steps one input may execute (compile time and `main` together). Importing
/// `Basic` and printing costs well under a tenth of this.
pub const STEP_BUDGET: u64 = 1_000_000;

/// Stack for the compiling harnesses: the size the WebAssembly build links with, so a stack
/// overflow found here also overflows in the browser. (The native CLI runs on 1 GiB.)
pub const COMPILER_STACK: usize = 256 << 20;

/// How long a harness that keeps working on one input goes on for, given its target's timeout in
/// `fuzz/targets.json`. It stops between steps, well inside that limit: an instrumented build on a
/// busy runner takes several times as long to reach it as a release build does.
fn input_deadline(target_timeout: u64) -> std::time::Duration {
    std::time::Duration::from_secs(target_timeout / 3)
}

/// Run `f` on a thread with the compiler's stack and forward its panic, if any.
fn on_compiler_stack<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("fuzz-compiler".into())
            .stack_size(COMPILER_STACK)
            .spawn_scoped(scope, f)
            .expect("spawn compiler thread");
        match handle.join() {
            Ok(value) => value,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// Arbitrary bytes into the lexer (invalid UTF-8 replaced, as a reader of the file would).
pub fn lexer(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let _ = jaic::lexer::lex(FileId(0), &text);
}

/// Bytes through the lexer and parser.
pub fn parser(data: &[u8]) {
    let text = String::from_utf8_lossy(data);
    let _ = jaic::parser::parse_file(FileId(0), &text);
}

/// What a program means to the playground: its compile errors (digits blanked, since a message
/// may name a line), and, for a program that compiled, how `main` ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Meaning {
    errors: Vec<String>,
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl Meaning {
    /// The meanings of a program and its rewritten self, judged the same way: when either text
    /// asks for memory by name or reads its own line numbers, neither is run. A rewrite may
    /// drop such a word (an unused `line_number` variable), and comparing a compiled-only
    /// meaning with a run one would call that a change.
    pub(crate) fn pair(before: &[u8], after: &[u8]) -> (Meaning, Meaning) {
        let compile_only = Self::unstable(before) || Self::unstable(after);
        (
            Self::judge(before, compile_only),
            Self::judge(after, compile_only),
        )
    }

    /// Whether running `source` proves nothing: it asks for memory by name (the sandbox has no
    /// memory cap, and `talloc(1 << 30)` in a loop is the program's doing), or it reads its own
    /// line numbers.
    fn unstable(source: &[u8]) -> bool {
        const UNSTABLE: [&str; 8] = [
            "alloc",
            "reserve",
            "New",
            "line_number",
            "stack_trace",
            "#line",
            "location",
            "Location",
        ];
        UNSTABLE
            .iter()
            .any(|w| source.windows(w.len()).any(|window| window == w.as_bytes()))
    }

    /// Compile `source` and, unless `compile_only`, run `main` in the sandbox.
    fn judge(source: &[u8], compile_only: bool) -> Meaning {
        let result = compile(source, compile_only);
        let mut errors: Vec<String> = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .map(|d| blank_digits(&d.message))
            .collect();
        errors.sort();
        let ran = errors.is_empty() && !compile_only;
        Meaning {
            errors,
            exit_code: result.exit_code.filter(|_| ran),
            stdout: if ran {
                blank_digits(&result.stdout)
            } else {
                String::new()
            },
            stderr: if ran {
                blank_digits(&result.stderr)
            } else {
                String::new()
            },
        }
    }

    pub(crate) fn error_count(&self) -> usize {
        self.errors.len()
    }

    pub(crate) fn errors_empty(&self) -> bool {
        self.errors.is_empty()
    }
}

/// `text` as a comparison key between a program and its reformatted self: without whitespace
/// (messages quote source), and with every number replaced by one `#`, hexadecimal ones too (line numbers
/// move, addresses differ between runs).
fn blank_digits(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_number = false;
    for c in text.chars().filter(|c| !c.is_whitespace()) {
        let number = c.is_ascii_digit() || (in_number && (c.is_ascii_hexdigit() || c == '_'));
        in_number = number;
        if !number {
            out.push(c);
        } else if !out.ends_with('#') {
            out.push('#');
        }
    }
    out
}

fn compile(source: &[u8], compile_only: bool) -> jai_wasm::play::PlayResult {
    let mut files = BTreeMap::new();
    files.insert("main.jai".to_string(), source.to_vec());
    let options = PlayOptions {
        budget: Some(STEP_BUDGET),
        compile_only,
        diagnostics: jaic::render::Style::PLAIN,
    };
    on_compiler_stack(|| run_with(&files, "main.jai", options))
}

pub(crate) fn play(source: &[u8], compile_only: bool) {
    let result = compile(source, compile_only);
    if verbose() {
        eprintln!(
            "{}{:?}\n{}",
            result.rendered, result.diagnostics, result.stdout
        );
    }
}

/// The whole front end on a single-file program (raw bytes, so invalid UTF-8 reaches the
/// compiler's own reader) with the real stdlib: parsing, every `#run`, type checking and
/// lowering, but not `main`.
pub fn check(data: &[u8]) {
    play(data, true);
}

/// [`check`], then `main` under the remaining interpreter budget.
pub fn interp(data: &[u8]) {
    play(data, false);
}

/// A metaprogram from [`metaprogram::program`] (workspaces, intercepts, `#insert`), compiled and
/// run like [`interp`]. Set `JAI_FUZZ_VERBOSE` to print it.
/// The source [`metaprogram`] runs for `data`.
pub fn metaprogram_source(data: &[u8]) -> String {
    metaprogram::program(data)
}

pub fn metaprogram(data: &[u8]) {
    let source = metaprogram::program(data);
    if verbose() {
        eprintln!("{source}");
    }
    play(source.as_bytes(), false);
}

/// A program from the grammar-based generator, compiled and run like [`interp`]. Set
/// `JAI_FUZZ_VERBOSE` to print the generated source.
pub fn generated(data: &[u8]) {
    let source = generate::program(data);
    if verbose() {
        eprintln!("{source}");
    }
    play(source.as_bytes(), false);
}

/// The LSP position of byte `at` (snapped to a character boundary) in `text`.
fn position(text: &str, mut at: usize) -> Position {
    at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    Position {
        line: text[..line_start].matches('\n').count() as u32,
        character: text[line_start..at].encode_utf16().count() as u32,
    }
}

/// Byte offsets to query in `text`: spread over the document, the end of every word in the
/// first stretch, and one past the end.
fn probe_offsets(text: &str) -> Vec<usize> {
    let mut out: Vec<usize> = (0..=16).map(|i| text.len() * i / 16).collect();
    let bytes = text.as_bytes();
    out.extend(
        (1..bytes.len().min(2048))
            .filter(|&i| {
                (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_')
                    && !(bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_')
            })
            .take(48),
    );
    out.sort_unstable();
    out.dedup();
    out
}

fn query_all(session: &Session, uri: &DocumentUri, text: &str) {
    let _ = session.diagnostics(uri);
    let _ = session.document_symbols(uri);
    let _ = session.semantic_tokens(uri);
    let offsets = probe_offsets(text);
    for &at in &offsets {
        let p = position(text, at);
        let _ = session.hover(uri, p);
        let _ = session.definition(uri, p);
    }
    // Completion compiles the text with the word at the cursor cut out, a fresh compile per
    // offset, so it gets two offsets only (libFuzzer needs many executions per second).
    let step = offsets.len().div_ceil(2).max(1);
    for &at in offsets.iter().skip(step / 2).step_by(step) {
        let _ = session.completion(uri, position(text, at));
    }
    // Positions past the end of a line and past the end of the document are errors, not panics.
    let last = position(text, text.len());
    for p in [
        Position {
            line: last.line,
            character: last.character + 1,
        },
        Position {
            line: last.line + 1,
            character: 0,
        },
        Position {
            line: 0,
            character: u32::MAX,
        },
    ] {
        let _ = session.hover(uri, p);
        if p.line == last.line + 1 && p.character == 0 {
            // One completion past the end of the document: a compile each, so no more.
            let _ = session.completion(uri, p);
        }
    }
}

/// A document opened in a type-checking session (the playground's bundled stdlib), queried for
/// hover, definition and completion at many offsets, then edited and queried again.
pub fn lsp(data: &[u8]) {
    let text = String::from_utf8_lossy(data).into_owned();
    on_compiler_stack(|| {
        let mut session = Session::new(Limits::default(), lsp_environment());
        let uri = DocumentUri::parse("file:///workspace/main.jai").expect("valid uri");
        if session.open(uri.clone(), 1, text.clone()).is_err() {
            return;
        }
        query_all(&session, &uri, &text);
        // An edit typical of typing: cut the middle third and insert a member access there.
        let (a, b) = (
            position(&text, text.len() / 3),
            position(&text, text.len() * 2 / 3),
        );
        let change = TextChange {
            range: Some(jai_language_server::Range {
                start: a,
                end: b,
            }),
            range_length: None,
            text: "x.".to_string(),
        };
        if session.change(&uri, 2, &[change]).is_ok()
            && let Ok(edited) = session.document_text(&uri).map(str::to_owned)
        {
            query_all(&session, &uri, &edited);
        }
        if verbose() {
            eprintln!("compiles: {}", session.compile_counts().0);
        }
    });
}

/// Push `stream` through a frame decoder in pieces of `chunk` bytes: what it gave, or `Err`
/// as soon as any push or the finish failed.
fn decode_chunked(
    stream: &[u8],
    chunk: usize,
    limit: usize,
) -> Result<(Vec<String>, Vec<jai_language_server::framing::Oversized>), ()> {
    let mut decoder = jai_language_server::framing::FrameDecoder::new(limit);
    let mut messages = Vec::new();
    for piece in stream.chunks(chunk) {
        messages.extend(decoder.push(piece).map_err(|_| ())?);
    }
    decoder.finish().map_err(|_| ())?;
    Ok((messages, decoder.take_oversized()))
}

/// The framing layer on raw bytes: where the bytes are cut must not change what comes out.
/// The first two bytes pick the piece size and the body limit; the rest is the stream.
fn lsp_framing(data: &[u8]) {
    let [chunk, limit, stream @ ..] = data else {
        return;
    };
    let chunk = usize::from(*chunk % 64) + 1;
    let limit = 16usize << (*limit % 6);
    let whole = decode_chunked(stream, stream.len().max(1), limit);
    let pieces = decode_chunked(stream, chunk, limit);
    match (&whole, &pieces) {
        (Ok(a), Ok(b)) => {
            assert_eq!(a.0, b.0, "messages differ at piece size {chunk}");
            assert_eq!(a.1, b.1, "oversized messages differ at piece size {chunk}");
        }
        (Err(()), Err(())) => {}
        _ => panic!("whole {whole:?} but pieces {pieces:?} at piece size {chunk}"),
    }
}

/// What `lines` encode to decodes back to them, cut into pieces of `chunk` bytes. Returns
/// the decoded messages, which are what the server would be handed over stdio.
fn framing_round_trip(lines: &[&str], chunk: usize) -> Vec<String> {
    let stream: Vec<u8> = lines
        .iter()
        .flat_map(|line| jai_language_server::framing::encode(line))
        .collect();
    let (messages, oversized) =
        decode_chunked(&stream, chunk, 1 << 20).expect("encoded messages decode");
    assert!(oversized.is_empty());
    assert_eq!(messages, lines, "round trip at piece size {chunk}");
    messages
}

/// Newline-separated JSON-RPC messages into the language server's JSON session, after a
/// standard `initialize` handshake. The same bytes also go to the framing layer, and as text
/// the lines are framed, cut into pieces and checked to come back unchanged. What the decoder
/// gives, from the framed lines and from the raw bytes read as a stream, is what the session
/// handles, as it is over stdio.
pub fn lsp_json(data: &[u8]) {
    lsp_framing(data);
    let chunk = data.first().map_or(1, |b| usize::from(*b % 64) + 1);
    let streamed = decode_chunked(data, chunk, 1 << 16)
        .map(|(messages, _)| messages)
        .unwrap_or_default();
    let Ok(text) = std::str::from_utf8(data) else {
        run_session(&streamed);
        return;
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let mut messages = framing_round_trip(&lines, chunk);
    messages.extend(streamed);
    run_session(&messages);
}

/// `messages` into a JSON session after a standard `initialize` handshake.
fn run_session(messages: &[String]) {
    on_compiler_stack(|| {
        let mut session = jai_language_server::JsonSession::new(
            Limits::default(),
            lsp_environment(),
        );
        let _ = session.handle_json(
            r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"capabilities":{}}}"#,
        );
        let _ = session.handle_json(r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#);
        for message in messages {
            let _ = session.handle_json(message);
        }
    });
}
