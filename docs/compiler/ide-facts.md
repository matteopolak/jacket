# IDE facts and span lookups

While `Compiler::ed` records, checking keeps what each name resolved to, each expression's type, and which bodies checked to the end (`IdeFacts`, `crates/jaic/src/ide/facts.rs`). Features holding a piece of syntax (language server, `jailint`) ask about it by source span through the lookups in `ide/span_index.rs`.

## How it works

Each lookup is a `Compiler` method, built on first use and shared until the record changes.

- `ide_entities_at(span)`: what the name at `span` resolved to (several for polymorphic instances).
- `ide_locals_declared_at(span)`: runtime variables declared there.
- `ide_procs_with_header(span)` / `ide_procs_named_at(span)` / `ide_uses_of_proc(proc)`: procedures by header, by name, and where a procedure is named.
- `ide_body_is_clean(span)`: the body checked to the end in every instance.

List answers are `Found<T>`, a cheap shared slice view that stays valid across further lookups.

- **Sketch mark.** `ide_sketch_polymorphs` checks polymorphic procedures nothing called, with stand-in types. What it adds comes after `IdeFacts::sketch_from`, and every lookup stops there (applied once in `Compiler::ide_sections`). Code reading `IdeFacts::refs` or the entity tables directly must apply `IdeFacts::sketched` itself.
- **Files.** Names are indexed wherever references were recorded; locals, headers and bodies only for recorded roots (`IdeRoot`, open documents).
- **Cache.** Dropped when reference, entity or procedure counts change, a sketch begins, or recording starts or stops. Ask after `ide_check_all`, not during a compile.

## Owners

Facts are recorded by the unit of checking that is running (`Owner`). `Recorder::enter` and `leave` bracket a unit; a nested unit takes over until it ends, so a body that resolves a constant does not own the constant's facts. Code outside a frame records under `Top`.

| Owner | Frame | Holds |
| --- | --- | --- |
| `Body(proc)` | `lower_body_uncached` | what one body checked, and the errors the queue reported for it |
| `Signature(proc)` | `signature`, and the header of a new instance in `instantiate` | parameter and result types, kept apart because a signature is checked once and a body again |
| `Entity(id)` | `resolve_entity` | a declaration's initializer or type |
| `Layout(struct)` | `layout_struct`, `default_initializer` | member types and field defaults |
| `PolyStruct(ps)` | creating an instance in `instantiate_struct` | binding the instance's parameters |
| `Sketch(proc)` | `ide_sketch_polymorphs` | the stand-in check of a polymorphic procedure no call instantiated |
| `Audit` | `ide_check_all` | what the audit reaches outside any other frame |

Every family keeps each owner's contribution apart, and `IdeFacts::retract(owner)` takes one owner's back so its unit can be checked again: `Compiler::ide_recheck_body` retracts a body and lowers it again, and the digest then equals a fresh compile's (`rechecking_a_body_restores_the_facts` checks every body of several examples). Readers go through accessors that fold the contributions, so they see what a merged map showed:

| Family | Storage | Fold |
| --- | --- | --- |
| `exprs`, `casts` | `Contributions<Span, _>` | the first owner's fact, `conflicting` when two checks differ |
| `receivers`, `fields`, `instances`, `callees`, `implicit_loop_names` | `Contributions<Span, Option<_>>` | `Some(None)` when checks disagree |
| `receiver_sets` | `Contributions<Span, Vec<_>>` | deduplicated concatenation |
| `for_expansions` | `Contributions<Span, Option<Vec<ProcId>>>` | union; none when any selection was ambiguous |
| `ainfo` | `Contributions<Span, (clock, Option<AInfo>)>` | the latest evaluation by any owner |
| `static_branches` | `Contributions<Span, bool>` | ran in any owner |
| `body_evals`, `dead_runs` | `Contributions<_, u32>` | sum over owners |
| `assigned` | `Contributions<EntityId, Vec<Span>>` | every owner's writes |
| `used`, `used_imports`, `member_uses`, `expanded_macros`, `macro_returners`, `selected_polymorphs`, `addr_taken` | `OwnedSet` | in the set while any owner noted it |
| `refs`, `calls`, `errors` | `OwnedLog<_>` | recording order; derefs to a slice |
| `failed_exprs` | `HashMap<Span, Owner>` | the owner whose check failed last |
| `provisional_errors` | `HashMap<ProcId, _>` | a body's last failed attempt, dropped with the body |

`calls` keeps one entry per owner and span (a polymorphic body's calls once per instance); `calls()` lists the first at each span, up to `MAX_CALLS`. An `OwnedLog` marks each owner's stretches; it is for families whose order or position matters (the sketch marks are lengths of `refs`).

Also per owner: `type_names` and `failed_runs` (the latest owner's), `param_names` (`insert_first`: the first owner does the work, the others hold the note), `insert_sources`, `expansions` (each site's distinct results over all owners, in the order sites began), `interpolations` and `note_readers` (once each), `skipped`, `refused`, `stand_ins`, `stand_in_members` and `sketch_signatures`. Retracting a body also drops its lifetime body.

Not per owner: `sketch_types` and `sketch_tried` (cleared when each sketch ends), the IR-global relocations of the lifetime sidecar (`lifetime_globals`, `lifetime_procedure_globals`; they describe the program, not a body), `lifetime_reach` and `last_entity`/`last_using_member` (one-slot hand-offs). A fact skipped because another owner already did the work (`param_names`) is not recorded again when that owner is retracted, so retract and re-check both owners together.

To convert a family, add the accessor, route the writer through it, retract it in `IdeFacts::retract`, add it to `ide::verify`, and compare digests of the examples and regressions before and after (`ide_facts_golden::sweep` with `JAIC_DIGEST_DIR`).

## Lifetime sidecar

With lint facts on (`IdeFacts::lint`), each checked body also records a compact event list for `pointer_lifetime` (`ide/lifetimes.rs`, `IdeFacts::lifetime_bodies`, per file through `lifetime_bodies_in`). It holds per-instance local identities, typed loads, stores and memory reads, index and field projections, view conversions, pointer copies (offsets, casts), returns and call results, selected callees with argument-to-parameter mapping, `#if` choices, macro and `#insert` output, and the final control edges from IR lowering (branches, switch, labelled jumps, short circuits, `defer` cleanup). No IR or second syntax tree is kept.

- Recorded only for real bodies: never for type-only checks, sketches or speculative contexts. A body publishes when it checks to the end; a failed retry removes its earlier record.
- Dependency bodies are recorded too: `jailint` infers each procedure's effects on its parameters from them (`lifetime_summary.rs`, callee-first over call-graph cycles). Call records keep each argument's type and constant value, and indirect calls through `Allocator.proc` are marked so allocate, resize and free modes can be told apart. Each body also lists its stack slots (owned storage, not escapes) and which blocks return normally.
- Reads that are not uses are skipped in O(1): a bare name as an assignment target or an `==`/`!=` operand is marked on the `FnCtx` before it is checked (`lifetime_nonuses`), so no later pass filters events.
- A struct and its first field share an address, so the lint keys places by address and checked type.
- Resource facts: local, scope and statement ends, by-value parameter copies, `Any` backing places versus spilled temporaries, and returns recorded after cleanup runs (with the value captured before it). A macro `defer` the caller owns is marked definite or conditional. Expanded macro and `#insert` events map back to the caller's source, so findings anchor at the call.
- Element facts: selected subscripts, integer `+`/`-` with constants, pointer offsets with their stride, and `for` entry and advance, so the lint can tell which slot a pointer or cursor names.
- Call targets: procedure addresses and callable results keep their finite set of possible procedures; anything else is Unknown. Runtime `if`/`switch`/`while`/`for` decisions keep their spans so strict findings can print the path.
- To add a fact, record it where the checked operands are known (`FnCtx::lifetime_store` for any store), never by re-reading source text.

## How to change it

- A new lookup: add a `OnceCell` to `Sections` in `span_index.rs`, build it from the record before the mark, return `Found`.
- Prefer a lookup here over a map in a feature; the second copy forgets the sketch mark.
- For cursor positions use `refs_at` / `member_use_at` in `facts.rs`, which match by offset instead of exact span.

Tests: `crates/jaic/tests/ide_span_index.rs`. `ide::verify` renders the facts and the hover and definition answers as a sorted digest, for comparing two analyses of one text ([edit replay](../tools/lsp-replay.md)).
