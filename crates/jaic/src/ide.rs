//! Facts for editors. While `Compiler::ed` records, checking keeps what each name resolved to, each expression's type, which bodies checked to the end and the extent of block and procedure scopes (`IdeFacts`, `crates/jaic/src/ide/facts.rs`). The queries below answer hover (`ide_hover`), completion (`ide_visible`, `ide_members`) and member receivers (`ide_receiver`) from those facts and the compiler's scopes. Features holding a piece of syntax (language server, `jailint`) ask about it by source span through the lookups in `crates/jaic/src/ide/span_index.rs`.
//!
//! ## Lookups
//!
//! Each lookup is a `Compiler` method, built on first use and kept until the record changes.
//!
//! - `ide_entities_at(span)`: what the name at `span` resolved to (several for polymorphic instances).
//! - Where several names are recorded at one span, an answer takes the smallest span, then the kind (`IdeWhat::rank`: an entity, procedures, a member, a type, a module), not the first recorded: an edit changes the order checks ran in.
//! - `ide_locals_declared_at(span)`: runtime variables declared there.
//! - `ide_procs_with_header(span)` / `ide_procs_named_at(span)` / `ide_uses_of_proc(proc)`: procedures by header, by name, and where a procedure is named.
//! - `ide_body_is_clean(span)`: the body checked to the end in every instance.
//!
//! List answers are `Found<T>`, a cheap shared slice view that stays valid across further lookups.
//!
//! - **Sketch runs.** `ide_sketch_polymorphs` checks polymorphic procedures nothing called, with stand-in types. What each run adds lies between the two `SketchMark`s of one `SketchRun` in `IdeFacts::sketch_runs`, and every lookup skips those ranges (applied once in `Compiler::ide_sections`, `Sketched::refs`). A body checked again after a sketch (`ide_replace_body`) records after the run, and `retract` moves the marks back by what it took from in front of them (`OwnedLog::count_before`). Code reading `IdeFacts::refs` or the entity tables directly must apply `IdeFacts::sketch_runs` itself.
//! - **Cache.** The maps of a document are dropped when a body is checked again or the file's spans moved (only for the documents touched), and when the count of references, entities or procedures changes or a sketch begins (for all).
//!
//! ## Owners
//!
//! Facts are recorded by the unit of checking that is running (`Owner`). `Recorder::enter` and `leave` bracket a unit; a nested unit takes over until it ends, so a body that resolves a constant does not own the constant's facts. Code outside a frame records under `Top`.
//!
//! | Owner | Frame | Holds |
//! | --- | --- | --- |
//! | `Body(proc)` | `lower_body_uncached`, and a callee checked when something asks (`ide_call_target_of`) in that body | what one body checked, and the errors the queue reported for it |
//! | `Signature(proc)` | `signature`, and the header of a new instance in `instantiate` | parameter and result types, kept apart because a signature is checked once and a body again; an instance outlives the body that first asked for it |
//! | `Entity(id)` | `resolve_entity` | a declaration's initializer or type |
//! | `Layout(struct)` | `layout_struct`, `default_initializer` | member types and field defaults |
//! | `PolyStruct(ps)` | creating an instance in `instantiate_struct` | binding the instance's parameters |
//! | `Sketch(proc)` | `ide_sketch_polymorphs` | the stand-in check of a polymorphic procedure no call instantiated |
//! | `Directive(d)` | `ide_in_directive`: a conditional, `#insert` or `using` item of a scope as it expands, an unnamed import as it resolves, a top-level `#run` or `#assert` | what a check made once as the program loads read. An edit does not make these checks again: when it makes again a name one of them looked up, the program is checked (`DeclarationRefused::ReadByDirective`) |
//! | `Callees(proc)` | `ide_call_target_at`, for a call in a body no check ran or in a procedure's header (a `#modify` block, a default argument) | what resolving the callees the editor asked about recorded. A declaration they looked up that changes takes it back, and they are asked about again |
//! | `Probe(proc)` | asking whether a procedure's parameters take code | the answer, kept for the first asker (`IdeFacts::note_probe`) |
//! | `Audit` | `ide_check_all` | what the audit reaches outside any other frame |
//! | `Exits` | `ide_note_never_returns`, after `ide_check_all` and after each edit | the dead code after a call to a procedure that never returns, which depends on every body |
//!
//! An instance of a polymorphic struct is keyed by its arguments. When a declaration that is a type argument goes or is made again (`Cli` in `Help(Cli)`), `ide_forget_instances_made_for` takes the instances made for it out of the tables, and the edit retracts `Owner::Layout` of each, together with the instances only those asked for (`Help(Serve)`, a member of `Help(Cli)`), so what laying them out recorded is not kept for a type nothing asks about.
//!
//! Checking a body again declares its constants and writes its lambdas again, as new entities and procedures. `Compiler::ide_recheck_body` takes back the facts of the old ones (`Owner::Entity` of the constants, the lambdas' bodies and signatures) and the next `ide_drop_unused` takes back the instances only they used.
//!
//! A declaration that failed and is resolved again takes back the error of the failed try (`Recorder::entity_retrying`), so what is left is what a fresh compile leaves.
//!
//! Every family keeps each owner's contribution apart, and `IdeFacts::retract(owner)` takes one owner's back so its unit can be checked again: `Compiler::ide_recheck_body` retracts a body and lowers it again, and the digest then equals a fresh compile's (`rechecking_a_body_restores_the_facts` checks every body of several examples). Readers go through accessors that fold the contributions, so they see what a merged map showed. The families and their storage:
//!
//! | Family | Storage |
//! | --- | --- |
//! | `exprs`, `casts` | `Contributions<Span, _>` |
//! | `receivers`, `fields`, `instances`, `callees`, `loop_hints` | `Contributions<Span, Option<_>>` |
//! | `receiver_sets` | `Contributions<Span, ReceiverSet>` |
//! | `for_expansions` | `Contributions<Span, Option<Vec<ProcId>>>` |
//! | `ainfo_notes` | `Contributions<Span, (u64, Option<AInfo>)>` |
//! | `static_branches` | `Contributions<Span, (bool, bool)>` |
//! | `body_evals`, `dead_runs` | `Contributions<_, u32>` |
//! | `assigned` | `Contributions<EntityId, Vec<Span>>` |
//! | `used`, `used_imports`, `member_uses`, `expanded_macros`, `macro_returners`, `selected_polymorphs`, `tried_instances`, `struct_instances`, `addr_taken` | `OwnedSet` |
//! | `refs`, `calls`, `errors` | `OwnedLog<_>` |
//! | `failed_exprs` | `HashMap<Span, Owner>` |
//! | `provisional_errors` | `HashMap<ProcId, _>` |
//!
//! `calls` keeps one entry per owner and span (a polymorphic body's calls once per instance); `calls()` lists the first at each span, up to `MAX_CALLS`. An `OwnedLog` marks each owner's stretches; it is for families whose order or position matters (the sketch marks are lengths of `refs`). Retracting a body also drops its lifetime body.
//!
//! To convert a family, add the accessor, route the writer through it, retract it in `IdeFacts::retract`, add it to `ide::verify`, and compare digests of the examples and regressions before and after (`ide_facts_golden::sweep` with `JAIC_DIGEST_DIR`).
//!
//! `tried_instances` holds every instance of a polymorphic procedure an owner asked for, chosen or not: overload resolution makes one for each candidate it tries. When an owner is checked again, the instances only it asked for are taken back with the instances it selected, so a call that tries a candidate leaves one instance, as a fresh check does. A polymorphic procedure keeps its sketch unless an instance was checked to the end or the macro was expanded (`Compiler::ide_instantiated`).
//!
//! When two instances of a polymorphic procedure fail with the same error, the whole-program check reports the one whose notes (where each was instantiated) come first in the source, not the one whose body was lowered first (`check_rest` in the language server).
//!
//! An edit that takes away text holding a call whose callee has a `#modify` block is refused (`DeclarationRefused::RanAtCompileTime`).
//!
//! ## Replacing one body
//!
//! `Compiler::ide_replace_body(id, text, body)` swaps the body of one procedure in a finished compile and checks it again, retracting what the old body recorded (`Owner::Body(id)`) so the facts end as a compile of the edited file leaves them. `text` is the whole file as it is now and `body` the byte range of the new block, `{` to `}`, in it. It returns `Err(Refused)` and changes nothing (except after `Refused::NeedsCompileTime`) when the procedure was not checked (`NotChecked`), is polymorphic, a macro, has instances or shares its body with another procedure (`NoSingleBody`), when the old or new body declares a procedure, struct, enum, compile-time run or other construct the compile keeps past the body (`Declares`), or when the new text is not one block or the old or new body holds a construct the parser reads leniently (`File::lenient`, which the file's parse reports) (`Syntax`); the caller then checks the whole program.
//!
//! `Refused::NeedsCompileTime` is the one refusal after which the compile has changed: the new body, or an instance it made, needed compile-time code after the interpreter closed (a `#run` in a constant it resolved, say). `call_with_dependencies` counts such a request in `IdeFacts::closed_calls`. The compile then answers for neither text and the caller drops it. A `#modify` block is the exception: editor compiles keep each block's result by its span, scope and argument values (`ProcState::modify_results`) while the interpreter is open, and a later check of the same call reads it back. `Refused::changed_compile` says which refusals leave the compile changed.
//!
//! On success it returns a `Replaced`: the errors of the new body and of the instances it made (`IdeFacts::errors` retracted by those owners), the errors the old body had that the compile no longer has (`taken_back`), and whether the instances and library bodies the body uses are not the ones the old body used (`reaches_beyond`).
//!
//! An edit moves every byte offset after it, and spans are absolute offsets held by facts, scopes, entities and the retained syntax trees. Instead of rewriting them, the new text becomes a source of its own, a segment (`SourceFile::segment`, `SourceMap::add_segment`). The new body is parsed with `parser::parse_block` under the segment's file id, so its spans point into the segment, at the offsets they have in the editor's text, and nothing outside the body changes, however the edit changes the lines after it.
//!
//! - A segment's text is the whole file as the edit left it (shared, not copied), so a span of the new body is an offset into the text the editor shows. `Segment::at` is the line of the block in that text.
//! - `SourceMap` keeps, per file, the blocks that have a segment: the lines they had in the file's own text and how many the segment has. `real_line_col(file, offset)` gives the line and column the editor shows: a segment is placed by the line it replaced, and an ordinary file's lines are counted after the blocks replaced above them.
//! - A body edited again replaces its entry in that table.
//! - Spans in different sources do not contain one another, so a lookup by position that needs a procedure's enclosing scopes (completion, signature help) must go through the segment's `Segment::of` and the body's header line; the facts of the new body itself are complete.
//! - Scopes (`IdeFacts::scopes`) are per owner, so a retracted body takes its scopes with it.
//!
//! Tests: `replacing_a_body_matches_a_fresh_compile` (edits that add and remove lines, compared with a compile of the edited text) and `replacing_bodies_by_themselves_keeps_the_facts` (every plain body of six examples) in `crates/jaic/tests/ide_facts_golden.rs`. `Naming::placed` writes places as `line:column`, which is how the two compare.
//!
//! ### Rebasing a file
//!
//! `Compiler::ide_rebase_file(file, text, to_doc)` (`crates/jaic/src/ide/rebase.rs`) folds the replaced bodies back into one file: every span of `file` and of its segments moves to the place `to_doc` gives in `text`, the file's text becomes `text`, and the segments retire. The compile then reads like a fresh compile of `text`, with spans in one file, and any query can run on it.
//!
//! - It works in place, in one pass per table: the retained syntax tree (`IdeFacts::trees`, parsed privately for open documents so it can be mutated) through the generalized `Relocator`, the procedures, signatures and `failed_body_lits`, the compiler tables (entities, scopes, modules, structs, fields, private type and procedure state) and every fact family (`IdeFacts::rebase`, `Respan`).
//! - A span `to_doc` cannot place lies in text an edit replaced. Tables that may keep such spans past a replacement (entities and scopes of an old body, stand-in types) are moved with the `stale` flag on: the span becomes `Span::NONE`, and maps keyed by span drop the entry (`rekey_map`, `rekey_set`). The keys of fact families are dropped the same way (`rekey_fact`): retracting the old body took back what it recorded, and a fact another owner recorded there goes with the text. The tree, the procedures and the facts' values are moved with it off; a span lost there is a bug, counted in `lost` and asserted in debug builds.
//! - `Err(RebaseRefused::NoTree)` when the file has no retained tree, or the tree is shared; the caller checks the program. `Err(RebaseRefused::Lost)` when a span has no place in the text now.
//!
//! Test: `rebasing_matches_a_fresh_compile` in `crates/jaic/tests/ide_facts_golden.rs`.
//!
//! ### Callers: the language server
//!
//! `Compiler::ide_body_containing(file, start, end)` finds the innermost checked body whose braces enclose an edit; `ide_replace_body` returns the errors of the new body. A caller drops its own errors that lay inside the old block and adds those.
//!
//! `jai-language-server` keeps the compile of the program and, when one open file differs from what the compile read and the difference lies inside one such body, replaces that body (`Cache::replace_body`) instead of checking the program. A compile in which compile-time code failed, an unusable compile, and a file with `MAX_REPLACED` (64) replaced parts make it check the program.
//!
//! - `crates/jai-language-server/src/semantic/doc_map.rs` holds the edits of the file since the check: per replaced body its range in the compiled text, its range in the document, its segment and how far later edits moved it. `to_doc` and `to_compile` are binary searches over the runs, `segment_to_doc` places a span of a segment. Everything else keeps the compile's offsets and is never rewritten.
//! - `crates/jai-language-server/src/semantic/edited.rs` (`Edits`) pairs the map with the file and its current text; `Edits::place(span)` is the one crossing from a compile span to a range of the document.
//! - Queries read the compile through one conversion: `Analysis::at` turns a document offset into a part of the compile (the file or a replaced body's segment) and an offset in it, `Analysis::doc_span` turns a compile span back into the document, and whole-file queries iterate `Placement::parts`.
//! - The lints read a file's tree and text whole, so the lint job settles the analysis first (`settle` in `crates/jai-language-server/src/semantic/cache/replace.rs`): `ide_rebase_file` moves the compile to the document's text, the cache moves its kept errors the same way and clears what it derived from the old spans (enriched errors). It tells the lint summaries which file moved (`ProgramSummaries::moved`), and the lint pass updates them rather than building them again. A failed rebase drops the analysis and the program is checked.
//!
//! `edit_bench` (in `crates/jai-language-server/examples`) runs the round an editor asks for after an edit and prints, for each round, how many compiles it started.
//!
//! ```sh
//! cargo run --release -p jai-language-server --example edit_bench -- examples/game2d examples/game2d/game/main.jai 97
//! ```
//!
//! Test: `replay::body_edits_replace_the_body_in_the_kept_compile` compares every answer of a whole round (diagnostics, lints, hover, definition, references, completion, signature help, semantic tokens, inlay hints, code actions) with a fresh session after each edit, and asserts no program was compiled for the body edits.
//!
//! ## Lifetime sidecar
//!
//! With lint facts on (`IdeFacts::lint`), each checked body also records a compact event list for `pointer_lifetime` (`ide/lifetimes.rs`, `IdeFacts::lifetime_bodies`, per file through `lifetime_bodies_in`). It holds per-instance local identities, typed loads, stores and memory reads, index and field projections, view conversions, pointer copies (offsets, casts), returns and call results, selected callees with argument-to-parameter mapping, `#if` choices, macro and `#insert` output, and the final control edges from IR lowering (branches, switch, labelled jumps, short circuits, `defer` cleanup). No IR or second syntax tree is kept.
//!
//! - Recorded only for real bodies: never for type-only checks, sketches or speculative contexts. A body publishes when it checks to the end; a failed retry removes its earlier record.
//! - Dependency bodies are recorded too: `jailint` infers each procedure's effects on its parameters from them (`lifetime_summary.rs`, callee-first over call-graph cycles). Call records keep each argument's type and constant value, and indirect calls through `Allocator.proc` are marked so allocate, resize and free modes can be told apart. Each body also lists its stack slots (owned storage, not escapes) and which blocks return normally.
//! - Each body record has a `generation`, unique in the process; a body checked again (`ide_replace_body`) gets a new one and a rebase keeps it. `ProgramSummaries` built for the whole program keep each procedure's generation, the call graph, every summary after each pass, and the procedures read summaries were solved for (`Kept` in `lifetime_summary.rs`). After a body edit, `Summaries::update` solves again only the procedures whose generation changed, that are new or gone, whose summary names code in another file that moved, whose value targets (`Universe::differences`) or compile-time-only status changed, and every caller of one of them, through the old and the new call graph. Before each pass the other procedures take the summary they had after that pass in the last build, which is what a caller reads in a full build; each pass skips the components with no procedure to solve. A change to the allocators, to the globals' targets or to the scoped pointers builds again. A summary's effect chains hold sites relative to its procedure's header (`Site` in `lifetime_summary.rs`), so a procedure that an edit only moved keeps its summary; a site in another file than the header keeps its span. Debug builds check every update against a full build (`ProgramSummaries::get`).
//! - `ProgramSummaries::get` is called once per call a rule looks at, so it decides whether the held summaries are current without walking the bodies: `jaic::ide::lifetimes::records_made` counts the records made in the process, and only when it changed since the last look are the generations compared.
//! - `context_types` lists the types of the `context` the body reads, nothing more, so a record does not depend on whether `Context` was resolved when the body was checked (a body checked inside an early `#run` and again later records the same). `jailint`'s allocator analysis puts the program's `Context` in front.
//! - Reads that are not uses are skipped when recorded: a bare name as an assignment target or an `==`/`!=` operand is marked on the `FnCtx` before it is checked (`lifetime_nonuses`), so no later pass filters events.
//! - A struct and its first field share an address, so the lint keys places by address and checked type.
//! - Resource facts: local, scope and statement ends, by-value parameter copies, `Any` backing places versus spilled temporaries, and returns recorded after cleanup runs (with the value captured before it). A macro `defer` the caller owns is marked definite or conditional. Expanded macro and `#insert` events map back to the caller's source, so findings anchor at the call.
//! - Element facts: selected subscripts, integer `+`/`-` with constants, pointer offsets with their stride, and `for` entry and advance, so the lint can tell which slot a pointer or cursor names.
//! - Call targets: procedure addresses and callable results keep their finite set of possible procedures; anything else is Unknown. Runtime `if`/`switch`/`while`/`for` decisions keep their spans so strict findings can print the path.
//! - To add a fact, record it where the checked operands are known (`FnCtx::lifetime_store` for any store), never by re-reading source text.
//!
//! ## Names bound to another declaration
//!
//! A use of a constant written `X :: Y;` records what `X` stands for in `IdeRef::what` (the procedures, the type) and the constant itself in `IdeRef::alias` (`ide_is_alias`). Features that need the procedure (signature help, hover, inlay hints, call hierarchy through `ide_procedure_definition`) read `what`; definition, references and rename follow `alias`, so they stop at the `X :: Y;` line. The `Y` on that line is an ordinary use of `Y`.
//!
//! ## Adding a lookup
//!
//! - A new lookup: add a `OnceLock` to `Sections` in `span_index.rs`, build it from the references no sketch recorded, return `Found`.
//! - Prefer a lookup here over a map in a feature; the second copy forgets the sketch runs.
//! - For cursor positions use `refs_at` / `member_use_at` in `facts.rs`, which match by offset instead of exact span.
//!
//! Tests: `crates/jaic/tests/ide_span_index.rs`. `ide::verify` renders the facts and the hover and definition answers as a sorted digest, for comparing two analyses of one text (edit replay).
mod audit;
mod completion;
mod declarations;
pub(crate) use self::declarations::FailedIndex;
pub use self::declarations::{DeclarationEdit, DeclarationRefused, DeclarationsEdited};
mod definition;
mod describe;
mod doc_site;
mod editor;
mod facts;
mod hover;
mod instances;
pub mod interval;
pub mod lifetimes;
pub mod lint_compile;
pub mod marks;
mod member_notes;
pub mod meta;
mod never_returns;
pub mod note_readers;
mod owned;
mod placed;
mod position_index;
mod removals;
pub use self::note_readers::{NoteReader, share_note_reads};
mod polymorphs;
pub use self::polymorphs::{IdePolymorph, IdeSpecialization};
pub(crate) mod rebase;
pub use self::rebase::RebaseRefused;
mod ran;
mod recorder;
mod replace;
mod snapshot;
pub use self::replace::{EditParse, Refused, Replaced};
mod recording;
mod references_out;
pub use self::references_out::{StdlibReference, references_json_lines};
pub(crate) mod sketch;
mod span_index;
pub use self::span_index::Found;
mod values;
#[cfg(feature = "testing")]
pub mod verify;

pub use self::editor::Editor;
pub(crate) use self::editor::StmtRecovery;
pub use self::facts::{
    CompileTimeReach, IdeCall, IdeCast, IdeExprFact, IdeFacts, IdeFieldSite, IdeHover, IdeKind,
    IdeLayout, IdeName, IdeOperatorHome, IdeReceiver, IdeRef, IdeRoot, IdeWhat, SketchMark,
    SketchRun,
};
pub(crate) use self::member_notes::for_header_types;
pub use self::owned::{Contributions, Directive, OwnedLog, Owner};
pub(crate) use self::recorder::Recorder;
pub(crate) use self::values::{AInfo, Narrowing};
