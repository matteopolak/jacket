//! Facts for editors. While `Compiler::ed` records, checking records what each identifier of the
//! user's files names and its type, and the extent of block and procedure scopes. The queries
//! below answer hover (`ide_hover`), completion (`ide_visible`, `ide_members`) and member
//! receivers (`ide_receiver`) from those facts and the compiler's scopes.
//!
//! While `Compiler::ed` records, checking keeps what each name resolved to, each expression's type, and which bodies checked to the end (`IdeFacts`, `crates/jaic/src/ide/facts.rs`). Features holding a piece of syntax (language server, `jailint`) ask about it by source span through the lookups in `ide/span_index.rs`.
//!
//! ## Lookups
//!
//! Each lookup is a `Compiler` method, built on first use and shared until the record changes.
//!
//! - `ide_entities_at(span)`: what the name at `span` resolved to (several for polymorphic instances).
//! - Where several names are recorded at one span, an answer takes the smallest span, then the kind (`IdeWhat::rank`: an entity, procedures, a member, a type, a module), not the first recorded: an edit changes the order checks ran in.
//! - `ide_locals_declared_at(span)`: runtime variables declared there.
//! - `ide_procs_with_header(span)` / `ide_procs_named_at(span)` / `ide_uses_of_proc(proc)`: procedures by header, by name, and where a procedure is named.
//! - `ide_body_is_clean(span)`: the body checked to the end in every instance.
//!
//! List answers are `Found<T>`, a cheap shared slice view that stays valid across further lookups.
//!
//! - **Sketch range.** `ide_sketch_polymorphs` checks polymorphic procedures nothing called, with stand-in types. What it adds lies between `IdeFacts::sketch_from` and `sketch_to`, and every lookup skips that range (applied once in `Compiler::ide_sections`, `Sketched::refs`). A body checked again after the sketch (`ide_replace_body`) records after `sketch_to`, and `retract` moves both marks back by what it took from in front of them (`OwnedLog::count_before`). Code reading `IdeFacts::refs` or the entity tables directly must apply `IdeFacts::sketched` itself.
//! - **Files.** Names are indexed wherever references were recorded; locals, headers and bodies only for recorded roots (`IdeRoot`, open documents).
//! - **Cache.** Dropped when reference, entity or procedure counts change, a sketch begins, or recording starts or stops. Ask after `ide_check_all`, not during a compile.
//!
//! ## Owners
//!
//! Facts are recorded by the unit of checking that is running (`Owner`). `Recorder::enter` and `leave` bracket a unit; a nested unit takes over until it ends, so a body that resolves a constant does not own the constant's facts. Code outside a frame records under `Top`.
//!
//! | Owner | Frame | Holds |
//! | --- | --- | --- |
//! | `Body(proc)` | `lower_body_uncached`, and a callee checked when something asks (`ide_call_target_of`) in that body | what one body checked, and the errors the queue reported for it |
//! | `Signature(proc)` | `signature`, and the header of a new instance in `instantiate` (its `$T` bindings included) | parameter and result types, kept apart because a signature is checked once and a body again; an instance outlives the body that first asked for it |
//! | `Entity(id)` | `resolve_entity` | a declaration's initializer or type |
//! | `Layout(struct)` | `layout_struct`, `default_initializer` | member types and field defaults |
//! | `PolyStruct(ps)` | creating an instance in `instantiate_struct` | binding the instance's parameters |
//! | `Sketch(proc)` | `ide_sketch_polymorphs` | the stand-in check of a polymorphic procedure no call instantiated |
//! | `Directive(d)` | `ide_in_directive`: a conditional, `#insert` or `using` item of a scope as it expands, an unnamed import as it resolves, a top-level `#run` or `#assert` | what a check made once as the program loads read. An edit does not make these checks again: when it makes again a name one of them looked up (or the entity of a named import does), the program is checked (`DeclarationRefused::ReadByDirective`), as when it makes again a name the layout of the `Context` read |
//! | `Callees(proc)` | `ide_call_target_at`, for a call in a body no check ran or in a procedure's header (a `#modify` block, a default argument) | what resolving the callees the editor asked about recorded. A declaration they looked up that changes takes it back, and they are asked about again |
//! | `Audit` | `ide_check_all` | what the audit reaches outside any other frame |
//!
//! An instance of a polymorphic struct is keyed by its arguments. When a declaration that is a type argument goes or is made again (`Cli` in `Help(Cli)`), `ide_forget_struct_instances` takes the instances made for it out of the tables and `Owner::Layout` of each back, so what laying them out recorded (the notes it read, its members) is not kept for a type nothing asks about.
//!
//! Checking a body again declares its constants and writes its lambdas again, as new entities and procedures. `Compiler::ide_recheck_body` takes back the facts of the old ones (`Owner::Entity` of the constants, the lambdas' bodies and signatures, marked `gone`) and the next `ide_drop_unused` takes back the instances only they used.
//!
//! A library body that is checked only for those that use it, and that no code uses (the program does: `runtime_entry` calls `main`), reports no error when an edit checks it again: its failures are for the lints, as they are in a fresh check (`main` taking parameters is found only there).
//!
//! A declaration that failed and is resolved again (the names it waited for arrived) takes back the error of the failed try (`Recorder::entity_retrying`), so what is left is what a fresh compile leaves.
//!
//! Every family keeps each owner's contribution apart, and `IdeFacts::retract(owner)` takes one owner's back so its unit can be checked again: `Compiler::ide_recheck_body` retracts a body and lowers it again, and the digest then equals a fresh compile's (`rechecking_a_body_restores_the_facts` checks every body of several examples). Readers go through accessors that fold the contributions, so they see what a merged map showed:
//!
//! | Family | Storage | Fold |
//! | --- | --- | --- |
//! | `exprs`, `casts` | `Contributions<Span, _>` | the first owner's fact, `conflicting` when two checks differ |
//! | `receivers`, `fields`, `instances`, `callees`, `implicit_loop_names` | `Contributions<Span, Option<_>>` | `Some(None)` when checks disagree |
//! | `receiver_sets` | `Contributions<Span, Vec<_>>` | deduplicated concatenation |
//! | `for_expansions` | `Contributions<Span, Option<Vec<ProcId>>>` | union; none when any selection was ambiguous |
//! | `ainfo` | `Contributions<Span, (clock, Option<AInfo>)>` | the latest evaluation by any owner |
//! | `static_branches` | `Contributions<Span, bool>` | ran in any owner |
//! | `body_evals`, `dead_runs` | `Contributions<_, u32>` | sum over owners |
//! | `assigned` | `Contributions<EntityId, Vec<Span>>` | every owner's writes |
//! | `used`, `used_imports`, `member_uses`, `expanded_macros`, `macro_returners`, `selected_polymorphs`, `tried_instances`, `addr_taken` | `OwnedSet` | in the set while any owner noted it |
//! | `refs`, `calls`, `errors` | `OwnedLog<_>` | recording order; derefs to a slice |
//! | `failed_exprs` | `HashMap<Span, Owner>` | the owner whose check failed last |
//! | `provisional_errors` | `HashMap<ProcId, _>` | a body's last failed attempt, dropped with the body |
//!
//! `calls` keeps one entry per owner and span (a polymorphic body's calls once per instance); `calls()` lists the first at each span, up to `MAX_CALLS`. An `OwnedLog` marks each owner's stretches; it is for families whose order or position matters (the sketch marks are lengths of `refs`).
//!
//! Also per owner: `type_names` (recorded, like references, only for the files the analysis covers) and `failed_runs` (the latest owner's), `param_names` (`insert_first`: the first owner does the work, the others hold the note), `insert_sources`, `expansions` (each site's distinct results over all owners, in the order sites began), `interpolations` and `note_readers` (once each), `skipped`, `refused`, `stand_ins`, `stand_in_members` and `sketch_signatures`. Retracting a body also drops its lifetime body.
//!
//! Not per owner: `sketch_types` and `sketch_tried` (cleared when each sketch ends), the IR-global relocations of the lifetime sidecar (`lifetime_globals`, `lifetime_procedure_globals`; they describe the program, not a body), `lifetime_reach` and `last_entity`/`last_using_member` (one-slot hand-offs). A fact skipped because another owner already did the work (`param_names`) is not recorded again when that owner is retracted, so retract and re-check both owners together.
//!
//! To convert a family, add the accessor, route the writer through it, retract it in `IdeFacts::retract`, add it to `ide::verify`, and compare digests of the examples and regressions before and after (`ide_facts_golden::sweep` with `JAIC_DIGEST_DIR`).
//!
//! The body of an instance a sketch made (stand-in types) records its lookups under its own `Body`; when an edit touches a name it looked up, it counts as the sketch looking it up (`Owner::Sketch`), which is made again with its procedure, and the body is not checked as a real one.
//!
//! When two instances of a polymorphic procedure fail with the same error, the whole-program check reports the one whose notes (where each was instantiated) come first in the source, not the one whose body was lowered first (`check_rest` in the language server).
//!
//! `Compiler::ide_recheck_body` also takes back the warnings and rejections (`Compiler::reject`) that lie in the procedure, which the check made again reports again when they still hold.
//!
//! `Compiler::ide_classes` gives one class per name: when checks of one text record several (a procedure and its baked copy), it is a constant if any of them says so, else the last recorded.
//!
//!
//! An edit that takes away text holding a call whose callee has a `#modify` block is refused (`RanAtCompileTime`): the block declares the names it assigns at that call, and making that again runs it.
//!
//! `tried_instances` holds every instance of a polymorphic procedure an owner asked for, chosen or not: overload resolution makes one for each candidate it tries. When an owner is checked again, the instances only it asked for are taken back with the instances it selected, so a call that tries a candidate leaves one instance, as a fresh check does. A polymorphic procedure keeps its sketch unless an instance was checked to the end or the macro was expanded (`Compiler::ide_instantiated`), whichever way the instance came to be.
//!
//! ## Replacing one body
//!
//! `Compiler::ide_replace_body(id, text, body)` swaps the body of one procedure in a finished compile and checks it again, retracting what the old body recorded (`Owner::Body(id)`) so the facts end as a compile of the edited file leaves them. `text` is the whole file as it is now and `body` the byte range of the new block, `{` to `}`, in it. It returns `Err(Refused)` and changes nothing when the procedure is polymorphic, a macro, was not checked, shares its body with another procedure (an instance of a polymorph), holds a construct the parser reads leniently (`File::lenient`, which the file's parse reports), or when the old or new body declares a procedure, struct, enum, import or compile-time run of its own (the compile keeps those past the body); the caller then checks the whole program.
//!
//! `Refused::NeedsCompileTime` is the one refusal after which the compile has changed: the new body, or an instance it made, needed compile-time code after the interpreter closed (a `#run` in a constant it resolved, say). `call_with_dependencies` notes the owner in `IdeFacts::closed_calls` when it is asked to run code with the interpreter closed. The compile then answers for neither text and the caller drops it. A `#modify` block is the exception: editor compiles keep each block's result by its span, scope and argument values (`ProcState::modify_results`) while the interpreter is open, and a later check of the same call reads it back.
//!
//! `Refused::DropsInstance` also comes after the check: the old body was the last to select an instance of a polymorphic procedure (`IdeFacts::selected_polymorphs`) and the new one does not, so the compile holds an instance a fresh compile would not make. `Refused::changed_compile` says which refusals leave the compile changed.
//!
//! On success it returns the errors of the new body and of the instances it made (`IdeFacts::errors` retracted by those owners), not every queued error.
//!
//! An edit moves every byte offset after it, and spans are absolute offsets held by facts, scopes, entities and the retained syntax trees. Rewriting them is O(spans) and the trees are shared. Instead the new text becomes a source of its own, a segment (`SourceFile::segment`, `SourceMap::add_segment`). The new body is parsed with `parser::parse_block` under the segment's file id, so its spans point into the segment, at the offsets they have in the editor's text, and nothing outside the body changes, however the edit changes the lines after it.
//!
//! - A segment's text is the whole file as the edit left it (shared, not copied), so a span of the new body is an offset into the text the editor shows. `Segment::at` is the line of the block in that text.
//! - `SourceMap` keeps, per file, the blocks that have a segment: the lines they had in the file's own text and how many the segment has. `real_line_col(file, offset)` gives the line and column the editor shows: a segment is placed by the line it replaced, and an ordinary file's lines are counted after the blocks replaced above them. That table has one entry per edited body, so an edit costs O(bodies edited), not O(spans).
//! - A body edited again replaces its entry; the earlier segment stays in the file table, unused, until the next full check.
//! - Spans in different sources do not contain one another, so a lookup by position that needs a procedure's enclosing scopes (completion, signature help) must go through the segment's `Segment::of` and the body's header line; the facts of the new body itself are complete.
//! - Facts that used to be global and took part (`IdeFacts::scopes`) are per owner now, so a retracted body takes its scopes with it.
//!
//! Chosen over offsets relative to a declaration anchor: that makes every span comparison and every slice of the text go through an anchor lookup, in a codebase with hundreds of places that read `span.start` and `span.end` directly. A segment needs no change to any of them: a span stays a plain offset into a text that exists.
//!
//! Tests: `replacing_a_body_matches_a_fresh_compile` (edits that add and remove lines, compared with a compile of the edited text) and `replacing_bodies_by_themselves_keeps_the_facts` (every plain body of six examples) in `crates/jaic/tests/ide_facts_golden.rs`. `Naming::placed` writes places as `line:column`, which is how the two compare.
//!
//! ### Rebasing a file
//!
//! `Compiler::ide_rebase_file(file, text, to_doc)` (`ide/rebase.rs`) folds the replaced bodies back into one file: every span of `file` and of its segments moves to the place `to_doc` gives in `text`, the file's text becomes `text`, and the segments retire (debug builds poison them). The compile then reads like a fresh compile of `text`, with spans in one file, and any query can run on it.
//!
//! - It works in place, in one pass per table: the retained syntax tree (`IdeFacts::trees`, parsed privately for open documents so it can be mutated) through the generalized `Relocator`, the procedures, signatures and `failed_body_lits`, the compiler tables (entities, scopes, modules, structs, fields, private type and procedure state) and every fact family (`IdeFacts::rebase`, `Respan`).
//! - A span `to_doc` cannot place lies in text an edit replaced. Tables that may keep such spans past a replacement (entities and scopes of an old body, stand-in types) are moved with the `stale` flag on: the span becomes `Span::NONE`, and maps keyed by span drop the entry (`rekey_map`, `rekey_set`). The keys of fact families are dropped the same way (`rekey_fact`): retracting the old body took back what it recorded, and a fact another owner recorded there goes with the text. The tree, the procedures and the facts' values are moved with it off; a span lost there is a bug, counted in `lost` and asserted in debug builds.
//! - Cost is O(spans of the file and its segments) once, after any number of body edits, instead of a check of the program.
//! - `Err(RebaseRefused::NoTree)` when the file has no retained tree, or the tree is shared; the caller checks the program.
//!
//! Test: `rebasing_matches_a_fresh_compile` in `crates/jaic/tests/ide_facts_golden.rs`.
//!
//! ### Callers: the language server
//!
//! `Compiler::ide_body_containing(file, start, end)` finds the innermost checked body whose braces enclose an edit; `ide_replace_body` returns the errors of the new body. A caller drops its own errors that lay inside the old block and adds those.
//!
//! `jai-language-server` keeps the compile of the program and, when one open file differs from what the compile read and the difference lies inside one such body, replaces that body (`Cache::replace_body`) instead of checking the program. A body that failed to check, a program with build metaprograms, a compile stopped before it finished and more than 64 replaced bodies make it check the program as before.
//!
//! - `semantic/doc_map.rs` holds the edits of the file since the check: per replaced body its range in the compiled text, its range in the document, its segment and how far later edits moved it. `to_doc` and `to_compile` are binary searches over the runs, `segment_to_doc` places a span of a segment. Everything else keeps the compile's offsets and is never rewritten.
//! - `semantic/edited.rs` (`Edits`) pairs the map with the file and its current text; `Edits::place(span)` is the one crossing from a compile span to a range of the document.
//! - Every request for a compile first tries to replace a body in the kept one, and answers from the analysis with its edits. Queries read it through one conversion: `Analysis::at` turns a document offset into a part of the compile (the file or a replaced body's segment) and an offset in it, `Analysis::doc_span` turns a compile span back into the document, and whole-file queries iterate `Placement::parts`. A fix with an edit in replaced text is left out.
//! - The lints read a file's tree and text whole, so the lint job settles the analysis first (`cache::settle`): `ide_rebase_file` moves the compile to the document's text, the cache moves its kept errors the same way and clears what it derived from the old spans (enriched errors). It tells the lint summaries which file moved (`ProgramSummaries::moved`), and the lint pass updates them rather than building them again. A failed rebase drops the analysis and the program is checked.
//! - An edit in a second file while bodies of another are replaced checks the program.
//! - One change that spans two bodies, a body that declares something, or a half-typed statement that does not parse checks the program as before.
//!
//! `edit_bench` (in `crates/jai-language-server/examples`) runs the round an editor asks for after an edit and prints, for each round, how many programs it compiled. Checking the program costs 1 compile per round; replacing the body costs 0, on `examples/game2d` (`game/main.jai:97`) and on `benchgen.py --lines 20000 --seed 1` (`main.jai:20252`). The summary updates and the lint reuse below cut the work inside that round, which `-timings_raw` or callgrind counts show, not the compile count.
//!
//! The lint pass runs again on the settled compile, reusing the findings of the statements the edit did not touch (lint reuse). What is left per request on the generated program is mostly lexing the 20,000-line file again for each of them, the UTF-16 position of every semantic token, and comparing the whole text in the doc-comment cache (`jaic_syntax::docs::trivia`). Read the cost of a change in `jai/stats` counts or callgrind instruction counts, not in the milliseconds the tool also prints.
//!
//! ```sh
//! cargo run --release -p jai-language-server --example edit_bench -- examples/game2d examples/game2d/game/main.jai 97
//! ```
//! Test: `replay::body_edits_replace_the_body_in_the_kept_compile` compares every answer of a whole round (diagnostics, lints, hover, definition, references, completion, signature help, semantic tokens, inlay hints, code actions) with a fresh session after each edit, and asserts no program was compiled for the body edits (language server edit replay).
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
//! - Reads that are not uses are skipped in O(1): a bare name as an assignment target or an `==`/`!=` operand is marked on the `FnCtx` before it is checked (`lifetime_nonuses`), so no later pass filters events.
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
//! - A new lookup: add a `OnceCell` to `Sections` in `span_index.rs`, build it from the record before the mark, return `Found`.
//! - Prefer a lookup here over a map in a feature; the second copy forgets the sketch mark.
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
pub mod interval;
pub mod lifetimes;
pub mod lint_compile;
pub mod marks;
mod member_notes;
pub mod meta;
mod never_returns;
pub mod note_readers;
mod owned;
mod position_index;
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
mod sketch;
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
