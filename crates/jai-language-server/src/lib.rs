//! Bounded source analysis shared by native LSP and the actual WebAssembly bridge.
//!
//! `crates/jai-language-server` is one JSON-RPC server: the `jailsp` binary for native editors (stdio, `Content-Length` framing) and the same `JsonSession` inside `jai_wasm.wasm` for the browser playground.
//!
//! Two layers:
//!
//! - **Syntax** (always on): lexer and parser diagnostics, semantic tokens, symbols, folding, selection ranges, `#load`/`#import` links. Works while the text does not parse.
//! - **Semantic** (when the session has an `Environment`): hover, completion, definition, references, rename, signature help, inlay hints, code actions, call hierarchy, code lenses, and jailint lints. Open documents are compiled with `jaic` and the compiler's editor facts are queried.
//!
//! Formatting runs `jaifmt` as a subprocess (see below); the formatter is written in Jai, so it is not built in.
//!
//! ## Sessions and compilation
//!
//! - `Session` holds versioned open documents. Each version is lexed and parsed once into declaration rows; positions are UTF-16, converted in `position::LineIndex::byte` only.
//! - Half-typed text is compiled as it stands. The editor lexer and parser recover at line and grammar boundaries, so nothing is patched first.
//! - `semantic.rs` compiles on demand and caches by source text. Open documents overlay the file system (`OverlayFs`). The root is the open document that `#load`s the file, else the project entry.
//! - With `compiler.ed` recording, sema writes what each name refers to into `IdeFacts` (IDE facts). `ide_check_all` lowers every non-polymorphic body; `ide_sketch_polymorphs` checks uninstantiated polymorphs once with stand-in types so hover works inside them.
//! - Compile-time code runs in `SandboxHost` under a block budget and a wall-clock limit (limits), so a looping `#run` traps at its own site.
//! - Code in an `#if OS == ...` branch the target skipped is checked by compiling for other targets in `OTHER_TARGETS` order.
//! - Projects built by a metaprogram are run; each workspace compiler becomes a `Program`, and `Analysis::focus(path)` picks the one that compiled a file.
//! - Config files apply on `didSave`, not while typing (saved configuration). Generic lenses aggregate real instances (polymorph reporting).
//!
//! ### Cache and memory
//!
//! A big compile is hundreds of MiB, so `semantic::Cache` keeps two compiles plus a few alternates for other targets, preferring the newest that checked, so a half-typed edit does not evict the last good one.
//!
//! - Per-request work is cached on `Document` or looked up by position index; never rescan the file.
//! - Each document version is lexed and parsed once, into a `jaic::parser::Syntax`: the tokens, comments and lexical errors (`Lexed`), the recovering parse (`IdeParse`) and whether the strict parser accepts the text. `Document::syntax()` is the text's and `Document::ide_syntax()` the masked `ide_text()`'s; an edit builds the new version's syntax to find its lexical damage, and the requests on that version share it. A feature that reads a document's tokens or tree takes them from there, not from `lex_ide` or `parse_file`.
//! - Call hierarchy reads procedure sites from the compile's kept tree of an open file (`Compiler::ide_tree`).
//! - Compiles share parse trees through `ParseReuse` (behind the thread-safe `SharedParseReuse`, which `jailint` also uses). Trees must never be mutated after parsing.
//! - Typing in a file a program never loaded does not recompile it (`OverlayFs` records every path a compile reads).
//! - Completion reuses a compile whose text matches up to the cursor expression.
//! - Diagnostics are debounced in `jailsp`, and the check stops when input arrives (`jaic::interrupt`).
//! - A request never compiles (`Session::defer_compiles`, on in `jailsp`). With no compile for the text it answers from the last one, offsets moved past the edit (`semantic::DocMap`), or leaves out what needs one, and queues the text for `warm_pending`, which compiles while input is quiet. Completion marks such answers `is_incomplete`; the client is asked to fetch inlay hints and semantic tokens again once the compile exists. Rename, a diagnostics pull and a code action request that names `source.fixAll.jailint` in `only` are the exceptions: their answer is the exact result (the lightbulb, which names no kind, never compiles).
//! - An edit inside one procedure body compiles nothing: the cache replaces that body in the kept compile, and the first request that needs document offsets moves the compile to the new text in place (`cache::settle`, `Compiler::ide_rebase_file`). Every request then answers from a compile of the text as it is. See IDE facts: replacing one body.
//! - Lints run after every compile, so a rule that reads other files must cache them.
//! - A compile nobody waits for has its own memory. `semantic::compile::compile` opens a region (`region.rs`, the global allocator `RegionAlloc` under `LargeBlocksToOs`) for indexing, probe and warm-up compiles: the small blocks it makes come from 256 KiB chunks reserved for it, and each chunk goes back to the OS when its last block is freed, which is when the compile is dropped. Inside a region freed blocks join their free neighbours (two bitmaps at the start of each chunk), and when the compile ends the whole pages of its free blocks are returned. The index, the open documents and the diagnostics already sent are made outside it, so a retired compile leaves no holes among them. After indexing Focus (no file open) the server held 3.3 times its live bytes resident (284 MB for 87 MB); with regions it holds 1.5 times (135 MB for 87 MB), and no region block is left; the allocations count is within 0.01% of the base and callgrind counts 1.0% more instructions (42.45 G to 42.86 G) for the size classes and the chunk lookup on every free. Measured with `tools/lsp/index_sandbox.py`. `JAILSP_REGIONS=off` turns regions off to compare.
//! - A compile an open document waits for (`Priority::Urgent`) is made without a region. It is kept, and the blocks its own work freed would stay dead in the region: nothing but that compile may take them, where the system allocator hands them to what is allocated next. Focus with `src/main.jai` open holds 649 MB resident either way, with the same live bytes (646.8 MB with this change, 649.2 MB without; instructions 42.68 G to 43.10 G, +1.0%). A kept region cost 697 MB, and coalescing did not close that gap: 121 MB of the compile's blocks are free when it ends.
//! - Whatever a compile keeps for later compiles is made with `jaic::placement::long_lived`, which runs it outside the region: the shared parse trees and texts (`SharedParseReuse`), the interner, the path cache, the unit cache's records, the build facts. A block that escapes anyway keeps only its 256 KiB chunk, never the compile. `region_freed.rs` and `region_freed_runs.rs` count the blocks regions hold: after a compile is retired and the session dropped it must be none, so a new escape fails the test. The second runs compile-time code (interpreter heap, a started program, a build metaprogram). Where a mutex boxes itself on its first lock (macOS), a lock that outlives the compile is made with `placement::mutex`, or taken with `placement::lock` when it is a `static`, so the box is not the compile's. After indexing Focus on macOS, 17 blocks (1.6 KB) of such locks, stored run results and build facts held 14 chunks (3.5 MiB); none is left.
//! - Start-up compiles each program once. `Session::run_unrecorded_builds` compiles every build metaprogram that might own the opened file to learn its recorded files; each of those compiles is now snapshotted and linted before the cache evicts it, and the one that owns the open file is evicted last, so indexing and the first publication reuse them. `tests/startup_compiles_once.rs` counts the compiles. On a generated four-entry project with a file open, compiles went from 11 to 8 and instructions from 14.13 G to 12.44 G (callgrind through `tools/lsp/index_sandbox.py --instructions`; `perf stat` hardware counters are not available in every VM). Nothing here touches the unit cache hooks, so the planned module cache is neither built nor blocked.
//! - Where a start-up's instructions go. Focus on macOS with `src/buffer.jai` open (`jailsp` under the bench sandbox, instructions from `proc_pid_rusage`, per thread from `thread_selfcounts`): a restart executes 44.7 G, a cold start 52.4 G. The compile of the program takes 22.2 G (the check of every body and the editor facts it records), the lints of the program's files 20.3 G (5.2 G of that is the lifetime summaries, made for the open file's first publication and reused by the lints of the other files), the diagnostics snapshot 0.3 G and the rest, parsing and outlines of the closed files and the idle warm-up, about 1.9 G. A cold start adds 7.7 G once, for the standard library's module list, which the index store keeps for the starts after it. Every program is compiled once and every file linted once, so there is no second pass to remove; what is left is the cost of one compile and one lint pass. A file opened after indexing ended compiles its program again (the index's compile is released when its snapshot is taken), which doubles a start that opens its files late.
//! - `jailsp` returns large blocks to the OS and trims after each compile; `large_alloc.rs`, `region.rs` and `memory.rs` are the crate's only `unsafe`.
//!
//! ### Requests without a compile
//!
//! Inlay hints, semantic identifier classes, format-string classifications and interpolation modes use `Session::checked` to retain the last checked facts during edits. It queues the background check and maps complete unchanged spans through `semantic::DocMap`; spans crossing an edit are omitted. `DocMap::between` finds each edited stretch (`semantic/diff.rs`): past the common prefix and suffix it diffs the lines (Myers, at most `MAX_LINE_EDITS` line edits, else one stretch), so the code between two separate edits keeps its facts. Span ends stay before text inserted at their boundary, while spans after the insertion move with their source. One map, `DocMap`, holds both kinds of edit: stretches found by comparing the texts and bodies or declarations replaced in a kept compile. An offset on the edge of an edit goes by a `Bias` each query names (`Outside`, `After` or `Inside`), so no query depends on a global rule. Hint source checks use the current text, and callee queries map current positions back to the checked text. A comment edit therefore does not replace the document with syntax-only colours and closing-brace hints.
//!
//! Handlers query the compile through `with_semantic` (exact text or nothing), `with_semantic_at` and `on_older_compile` (the last compile, for hover, definition, signature help and completion), so a new handler gets the rule by using them. `Session::background()` is the guard that lets a compile happen (diagnostics, `warm_pending`, rename). Tests: `tests/no_compile_in_requests.rs`; latency: `tools/bench/typing_latency.py` (`--immediate` types a key right after Enter).
//!
//! Outgoing call hierarchy also reads the last checked snapshot while an edit is pending. `hierarchy.rs` finds the caller in that snapshot, moves surviving call sites and same-file callee declarations to the current text, and omits calls whose text changed until they are checked again. It queues the fresh check without compiling in the request. Regression tests in `tests/hierarchy.rs` cover shifted declarations, removed calls and changed arguments.
//!
//! Diagnostics retain resolved call records for checked open documents separately from the compiler cache. Incoming and outgoing hierarchy therefore survive other documents' checks evicting a compiler. The records keep the caller's text, resolved declarations and callee content keys, without retaining compilers or library source. Closing a document drops its records; cache resets and changes to trust, check limits or workspace folders clear them. A changed external callee waits for a fresh check. The eviction regression checks larger unrelated files before asking for the original document's hierarchy, and asserts that neither request compiles.
//!
//! The retained records use the stored document identity, so filesystem-proven URI aliases share them. `uri_alias_tests.rs` checks incoming and outgoing requests through an alias without a new compile.
//!
//! A diagnostics pull whose check was stopped, failed or deferred is answered with `ServerCancelled` (-32802, `data.retriggerRequest: true`), never an empty report that would wipe the client's squiggles. A session with no environment reports its syntax diagnostics only. Pushed diagnostics leave such a document out until the next publication (`Session::publications`, `Session::run_semantic`, `Unchecked`).
//!
//! When the client advertises `workspace.didChangeWatchedFiles.dynamicRegistration`, `jailsp` registers watchers for `**/*.jai` and `**/jacket.toml` after `initialized`, so any client reports disk changes (created, changed, deleted files and settings). The VS Code client relies on this and has no watcher of its own.
//!
//! Refresh requests (`workspace/diagnostic/refresh`, `semanticTokens`, `inlayHint`, `codeLens`) are coalesced per method: while one is unanswered a further request is remembered and sent once when the client answers. A client that never answers a refresh therefore stops receiving that method's refreshes; there is no timeout.
//!
//! A cold file has no semantic snapshot to query. Integration tests that require its complete call tree first send `textDocument/diagnostic` for that document: the diagnostics pull checks its current text before returning. This also synchronizes an editor test after reverting an edit, without a delay or a retried navigation request.
//!
//! ### Feature list
//!
//! - **Completion**: scope and members come from the compiler; names whose type fits the expected type rank first; auto-import adds the `#import`/`#load` edit; call snippets and postfix snippets (`.if`, `.not`, `.ref`) when the client supports snippets. After a `Scope` value in a macro (`outer.`, a `#scope_caller` parameter) it offers the names visible in the scope at the point it was taken (locals declared later in the block are left out, as the compiler leaves them out); a macro with several call sites offers the names every call site has, and lists names only some have last, with the number of call sites in the detail. Hover and definition on `scope.name` show the declaration at each call site (`IdeReceiver::Scope` holds the scope and the number of entities declared when the name was checked; `Compiler::ide_merged_members` counts each name once over the call sites, linear in the names).
//! - **Outline** (document symbols): declarations nested under `#scope_*` sections and `#if`/`#else` blocks, with `#run`, `#insert`, `#placeholder` and `#load` listed in place; fields and members are children of their type. `analysis/outline.rs` collects the non-declaration sections, and `Session::document_symbols` nests them with the rows by the spans they cover.
//! - **Scope directives**: hover, signature help and outline details put the scope a top-level declaration is under in front of its signature: `#scope_file`, `#scope_module` or `#scope_export` (the default of a file with no directive, in a module and in a program's own files). Nothing is shown for locals, parameters and members. `scope_directive.rs` holds the one helper every surface uses.
//! - **Hints**: inferred types of variables and value constants (`NAME : float64 : 60.0`, accepting the hint writes the type), argument names (before a literal argument, `true`, `null` and strings included, of a parameter that shares its type with another one), `#run` values, closing-brace names (after the `}` of a procedure, struct or enum at least `inlayHints.closingBraceMinLines` lines long), loop value and index names and types.
//! - **Lenses**: "Run test" and "Debug test" over `@test` procedures of any file (the filter is relative to the test root, or to the project for a file outside `tests/`); "Run" and "Debug" over the top-level `main` of a file that is a program's entry (not a module's or a loaded file's). The command argument has `file`, `via` (`file`, `project` for a `jacket.toml` entry, `script` for a file a build metaprogram adds, known from the files its run recorded or, before it ran, from the literals of its `add_build_file` calls), `target` (the build script, else the file) and `projectRoot`; compile-time cost lenses.
//! - **Definition, references, rename**: from recorded references. A name bound to another declaration (`half :: half_fast;`, `Point :: Vec;`) is its own name: a use of `half` goes to the `half ::` line, its references and rename cover `half` only, and the `half_fast` on that line reaches `half_fast`. Signature help, hover, inlay hints and call hierarchy still use the procedure behind the alias. Rename refuses declarations outside project files. Definition on a note lists the compile-time code that read it, in any program of the check (note readers).
//! - **Declaration and implementation**: declaration is the declaration that introduced the name as written (an alias, a named import), read from syntax; definition also stops at an alias, and goes on only from the target's own name. Implementation is every procedure with a body that shares the name in the open files the file reaches (the overloads); procedure types, `#foreign` declarations and non-procedures have none. Both read the syntax layer, so they never wait for a compile.
//! - **Type hierarchy**: a struct's supertypes are the types its `using` and `#as using` members are declared with, its subtypes the structs in the open files that embed it (`type_hierarchy.rs`, from `Analysis::bases`). Names are matched, not resolved, and nothing waits for a compile.
//! - **Formatting** (`textDocument/formatting`, `rangeFormatting`, `onTypeFormatting`): runs `jaifmt --stdin`, with `--range START:END` for a range (the LSP range is turned into byte offsets from UTF-16 columns), in the document's folder so the nearest `jacket.toml` applies. `jaifmt` is the `formatter.path` setting, else the one next to the server, else the one on `PATH`; a file the config's `ignore` list covers is left alone. The answer is one edit that spans the changed lines, or none. A missing `jaifmt`, a text it rejects, a non-zero exit or more than 5 s gives no edits and a `window/logMessage`, never an error. `FormattingOptions` are ignored: `[format]` in `jacket.toml` decides. Typing `}` or `;` formats the range that was just finished: the block the `}` closed, or the line of the `;`. `jaifmt` formats whole top-level statements, so inside a procedure the whole procedure is formatted. Nothing changes when the text is already formatted or does not parse. The server waits for `jaifmt` (about 5 ms for a 20 KB file).
//! - **Linked editing**: a local variable, parameter or loop name is edited together with its uses. Only names the syntax layer binds to a single local and the check's references agree on; globals, members and types are not linked, nor is anything while the text has no compile.
//! - **Unreachable code**: a faded `unreachable_statements` warning. How a rule is shown (faded, struck through or plain) is its `tag` in the lint registry (`jaic::lints`); the server reads it, and decides nothing by rule name. A branch whose condition reads the compile target (`OS`, `CPU`, `ARCHITECTURE`, a size or alignment that differs between targets, or a constant made from them) is never faded, since another target takes the other branch; a read of the target is tracked through user constants by the checker (`Epochs::target_reads`).
//! - **Inactive `#if` arms**: an untaken `#if` arm whose condition reads the target or the build (the list above, or a `#module_parameters` value, or a constant made from one) is a Hint with the Unnecessary tag and no code, so it fades without a squiggle or a Problems entry. An untaken arm whose condition is made of literals and constants (`#if false`) stays an `unreachable_statements` warning.
//! - **Expansions**: `jai.showExpansion` shows what an `#insert`, `#run` or macro produced. `insert_lenses` puts *Show generated code* and *Open to the side* above each `#insert` token (*Generated code not available yet* when the check recorded none). An `#insert` expansion's document is the generated text alone, at `jaic::generated::uri` of its directive's place and text, which is how the debugger names it.
//! - **Semantic tokens**: the legend is append-only (`SemanticTokenKind`). `full`, `range` (the tokens that start in the range) and `full/delta` (one edit against the last answer sent for the document; the result ids are a counter, `JsonSession::token_results`). After an edit inside one procedure body of the compile the last whole answer was made from, `full` and `full/delta` classify that body again and keep the rest of the last answer, moved by the length change (`Session::spliced_pieces`); an edit that touches a quote, comment, brace, backslash, `#` or `@`, spans two bodies, or leaves the text lexically damaged classifies the whole document. `tests/token_splice.rs` compares the result with a whole classification after random edits.
//!
//! ### Lints and quick fixes
//!
//! Lints run on documents that parse. The `[lint]` table of the nearest `jacket.toml` sets levels; a `jacket.toml` with a problem stops the compile and lint diagnostics of the files under it until it is fixed (`jacket.toml` in the editor). Quick fixes carry the rule in `data.rule`; `source.fixAll.jailint` applies every machine-applicable fix. A lint's `fix` is its preferred quick fix when machine-applicable; its `alternatives` are further quick fixes that are never preferred and never part of `--fix` or `source.fixAll.jailint`. Compiler errors carry their notes, suggestions and `help` lines, with quick fixes for suggestions.
//!
//! ### Diagnostics' notes
//!
//! A note with a place (a secondary label, or `note:` with a span) is related information of its diagnostic. A note without one, and each `help` line, is a line of the message. A note in another file shows the diagnostic in that file too, at the note.
//!
//! Each note placed in the diagnostic's own document is also published as a hint diagnostic at the note's span, so every client can mark it (`protocol::wire::diagnostics_wire`):
//!
//! - its message is the note, then the whole diagnostic as `error: ...` (or `warning: ...`);
//! - its related information lists the diagnostic's place first, then the other notes;
//! - it has the diagnostic's `code` and `source`, and `data: {"related": true}`.
//!
//! A note on the diagnostic's own span gets no hint. Code actions ignore these hints in their context. The VS Code extension and the Neovim plugin draw a green wavy underline under them.
//!
//! ### Code actions with tab stops
//!
//! Code actions that leave the cursor on tab stops (*Add missing cases*, *Add missing fields*) send a `SnippetTextEdit` to a client that sets `workspace.workspaceEdit.snippetEditSupport` (VS Code does). Any other client gets the same edit as plain text, without body lines.
//!
//! ### Project settings
//!
//! ```toml
//! [project]
//! entry = ["first.jai", "src/main.jai"]   # what jaic is given
//! import-path = ["vendor/modules"]        # extra module folders
//! ```
//! Without `entry`, the server infers `build.jai`, `first.jai`, `main.jai` or `src/main.jai` in the project folder. In a workspace folder without a `jacket.toml`, a `build.jai`, `first.jai` or `main.jai` in any subfolder is the entry of its own program, unless another entry loads it. A subfolder under a `jacket.toml` belongs to that project, and folders such as `.git`, `target` and `node_modules` are not searched.
//!
//! ## Changing the server
//!
//! - The checker never asks "am I in an editor"; it calls a policy method on the `Recorder` trait (`ide/recorder.rs`), which gives the build answer when not recording.
//! - To record more facts, add an event to `Recorder` or an `ide_*` call guarded by `self.ed.is_live()`. Sema never reads `IdeFacts`.
//! - Hover signatures: `hover::wrap_signatures` breaks a `Block::Code` header line wider than 80 columns into one parameter per line (trailing commas, then `)` and the results). It runs at render time, so every hover and overload line gets it; other code lines are untouched.
//! - New hover content: a `hover::Block` kind. New block scope: call `ide_scope_span`. New expansion kind: add an `IdeExpansionKind` and handle it in `features.rs`.
//! - New request: add it to `Request::METHODS` or `Notification::METHODS` and an arm in `JsonSession`.
//! - Token legend: append a `SemanticTokenKind`, never reorder.
//! - Which callees take a format string is their `@PrintLike` note, read by `Session::format_calls`. The `%` rules in `format.rs` must stay in step with the print code in `stdlib/Basic/format.jai`.
//! - Tests: `crates/jai-language-server/tests/` and `crates/jai-wasm/src/language_server.rs`; `node tools/browser/check_scripting_wasm.ts <wasm>` runs them against the real module.
//!
//! ## Settings and environment
//!
//! - `JAIC_STDLIB`, `JAIC_PRELUDE`: see prelude selection.
//! - `jai` settings: `completion.autoImport` (true), `completion.callSnippets` (`addParentheses`, `fillArguments`, `none`), `inlayHints.closingBraceMinLines` (25, 0 off), `tests.codeLens` (true), `codeLens.run` (true), `formatter.path` (`jaifmt`; empty looks for it), `trusted` (true; false runs no compile-time code, see workspace trust), `indexing` (`programs` leaves out test programs, `all`, `open` checks only open and reloaded ones; unset, the first open of a project asks, with `programs` first, checks only open files until answered, and keeps the answer per project in the index store, and `jai/setIndexing` changes it). The initialization option `programStatus` (false) makes `jailsp` send `jai/programs` notifications, `{ checking, programs: [{ uri, unloaded }], indexing, memory?, memoryResident?, memoryLimit?, progress? }`: `progress` is `{ finished, total, percentage?, message }` while the workspace is indexed (the same as the work-done progress, only moving forward, with `percentage` left out when compile-time code runs, and sent whether or not the client shows work-done progress), `memory` is the memory the server holds (`phys_footprint` on macOS, anonymous resident plus swapped on Linux, private bytes on Windows), whether it is in RAM, compressed or swapped; `memoryResident` is the part in RAM now; `memoryLimit` is the cap the allocator counts live bytes against, so `memory` is what compares with it; each is left out when unknown, and a change of `memory` or `memoryResident` alone is sent at most every three seconds. Indexing is also reported as work-done progress titled `jacket`, only for a client that advertises `window.workDoneProgress`; a client that shows `progress` itself (the VS Code extension) leaves that capability out and gets none. The initialization option `handlesUpdates` (false) makes `jailsp` send `jai/updateAvailable` instead of showing a newer-release message itself (update notice).
//! - Cache constants in `semantic.rs` (`CACHED`, `ALTERNATES`, ...); `Limits` caps documents, sizes and messages.
//! - Benchmark: `python3 tools/bench/main.py lsp`.
//!
//! ```sh
//! cargo run -p jai-language-server --bin jailsp
//! ```
//! ## Protocol and crates
//!
//! `jaic`, `jailint`, `serde_json`. LSP 3.17 over JSON-RPC 2.0. The browser reaches it through `engine.lsp(message)` (playground).
mod analysis;
mod asm;
mod auto_import;
mod call_snippets;
mod closing_hints;
mod compile_costs;
mod completion_wire;
mod config;
mod dependencies;
mod doc_view;
pub(crate) use jaic::docs;
mod document;
mod exports;
pub(crate) mod features;
pub(crate) mod format;
mod formatting;
pub mod framing;
mod hierarchy;
pub(crate) mod hover;
mod interpolation;
#[cfg(unix)]
pub mod large_alloc;
mod lexical_recovery;
pub mod lints;
pub mod manifest;
mod memory;
mod minimal_edits;
mod model;
mod module_arguments;
mod modules;
mod named_arguments;
pub mod pacing;
mod path_completion;
mod polymorphs;
mod position;
mod project;
mod protocol;
mod refactor;
pub mod region;
mod run_lenses;
mod scope_directive;
mod selection;
mod semantic;
#[cfg(not(target_arch = "wasm32"))]
pub mod services;
mod session;
mod struct_literal;
mod suggestion_fixes;
mod test_lenses;
mod type_hierarchy;
#[cfg(windows)]
pub mod windows_alloc;

pub use call_snippets::CallSnippets;
pub use document::{DocumentUri, TextChange, VirtualSources};
pub use manifest::dependencies::{
    Request as DependencyRequest, Source as DependencySource, Standing as DependencyStanding,
};
pub use model::{
    CallHierarchyCall, CallHierarchyItem, CodeAction, CodeLens, Command, CompletionData,
    CompletionItem, CompletionKind, CompletionList, Diagnostic, DiagnosticCode, DiagnosticSeverity,
    DocumentSymbol, Expansion, FoldingRange, Hover, InlayHint, InlayHintKind, Location,
    MarkupContent, MarkupKind, RelatedInformation, SelectionRange, SemanticToken,
    SemanticTokenKind, SignatureHelp, SignatureInformation, SnippetEdit, SymbolInformation,
    SymbolKind, TextEdit, TypeHierarchyItem,
};
pub use position::{Position, Range};
pub use protocol::{
    JsonSession, ProtocolError, RequestId, UpdateAvailable, current_step, message_too_large,
    oversized_replies,
};
pub use semantic::{
    CompileKind, CompileRecord, CompileWork, DeclarationFallback, DeclarationFallbacks,
    ProgramReads, TextWork,
};
pub use semantic::{Environment, SemanticAnalysisContext, SemanticCoverage, SemanticPath};
pub use session::{Session, Stage, verify_relexing};

const MIB: usize = 1024 * 1024;

/// Safety caps, not working limits: a document or message past one is refused and the user is
/// told, and the server itself never stops for it. The defaults are far above any source file
/// (generated bindings of several MiB are routine); `Limits::browser` is for the playground, which
/// shares one wasm heap with the page.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Most documents open at once, `jacket.toml` files included.
    pub documents: usize,
    /// Largest text of one open document.
    pub document_bytes: usize,
    /// Total of every open document's text and URI.
    pub workspace_bytes: usize,
    /// Largest incoming JSON message.
    pub message_bytes: usize,
    /// Largest total of the messages sent in answer to one message.
    pub output_bytes: usize,
    /// Most tokens in one document; past it the document gets no syntax navigation.
    pub tokens: usize,
    /// The deepest bracket nesting plus the longest run of prefix operators a document may have
    /// before it is left unparsed (its tokens are still kept).
    pub recursive_tokens: usize,
    /// Most results of one workspace-symbol query.
    pub symbols: usize,
    /// Most items of one completion list. A list cut short is marked incomplete, so the editor
    /// asks again as more is typed; every item costs time to describe and send.
    pub completions: usize,
    /// Declarations recorded per document for navigation (symbols, rename, highlights).
    pub rows: usize,
    /// Most changes in one `didChange`.
    pub edits: usize,
    /// How many cancelled and completed request ids are remembered; 0 remembers none, so a
    /// cancellation arriving before its request is ignored.
    pub cancelled_requests: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            documents: 512,
            document_bytes: 32 * MIB,
            workspace_bytes: 256 * MIB,
            message_bytes: 64 * MIB,
            output_bytes: 128 * MIB,
            tokens: 64_000_000,
            recursive_tokens: 96,
            symbols: 1024,
            completions: 200,
            rows: 4_000_000,
            edits: 4096,
            cancelled_requests: 128,
        }
    }
}

impl Limits {
    /// Smaller caps for the browser build.
    pub fn browser() -> Self {
        Self {
            documents: 64,
            document_bytes: 4 * MIB,
            workspace_bytes: 32 * MIB,
            message_bytes: 16 * MIB,
            output_bytes: 32 * MIB,
            tokens: 4_000_000,
            rows: 500_000,
            ..Self::default()
        }
    }
}

/// Why the session refused a change: a malformed input, a limit, or a document in the wrong state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// The text says why the URI is not accepted.
    Uri(&'static str),
    /// The text says why the position is not valid.
    Position(&'static str),
    /// The text says which limit was exceeded.
    Limit(&'static str),
    MissingDocument,
    AlreadyOpen,
    StaleVersion,
    /// The text says why the edit is not valid.
    InvalidEdit(&'static str),
    /// The check a diagnostics pull needs was stopped, failed or deferred; asking again
    /// after newer input has settled gives the answer.
    CheckUnavailable,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::Uri(t) | Self::Position(t) | Self::Limit(t) | Self::InvalidEdit(t) => *t,
            Self::MissingDocument => "document is not open in this session",
            Self::AlreadyOpen => "document is already open",
            Self::StaleVersion => "document version must strictly increase",
            Self::CheckUnavailable => "the check did not finish",
        };
        f.write_str(text)
    }
}

impl std::error::Error for Error {
}

/// `macro` marks a procedure declared `#expand`; `documentation` marks code in a comment's Jai
/// code block; `deprecated` marks a use of something marked `#deprecated`; `test` marks a `@test`
/// or `@bench` note.
pub const TOKEN_MODIFIERS: &[&str] = &[
    "declaration",
    "readonly",
    "macro",
    "documentation",
    "deprecated",
    "test",
];

/// Hand the pages a compile freed back to the system: `large_alloc` on Unix, mimalloc on Windows.
pub fn release_free_memory() {
    #[cfg(unix)]
    large_alloc::release_free_memory();
    #[cfg(windows)]
    windows_alloc::release_free_memory();
}
