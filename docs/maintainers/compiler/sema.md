# Semantic analysis

Notes on `crates/jaic/src/sema`: module loading, declarations, calls and polymorphism, macros, and the end-of-compile checks. User-facing behaviour is in the [language docs](../../README.md#the-language); this page is for people changing the checker.

Sema is demand-driven: a declaration is resolved when something needs it, and checking a body lowers it to [IR](ir.md) in the same pass.

## Checker structure

### Compiler state

`Compiler` (`mod.rs`) keeps its state in one struct per concern, each in its own file:

- `ct` compile-time state (interpreter, top-level `#run`s), `src` files and parse-ahead, `diag` warnings, `epochs` counters that stamp cached failures, `ty` the type table, `ns` modules, scopes and entities, `caches` memoised lookups, `pr` procedures and the body queue, `out` the IR program and pooled constants, `meta` workspace and records, `ed` the editor analysis.
- A new field goes in the group it belongs to. Keep groups disjoint so a method can borrow one mutably while reading another. A helper that touches one group is a method on that group.

### Modules and top-level expansion

- `load_module` keys a module by path and parameter values. The first `#module_parameters` list is part of the instance key; the second is shared program parameters.
- All member lookup goes through `module_lookup` (plain `#import`, `M.name`, `using M;`, re-exports). A new kind of module member goes there.
- `expand_all` first expands imports and `#if` items whose condition is a plain constant, so `#add_context` lands before a `#run` lays out the Context. It reruns after each source a metaprogram adds, visiting only unsettled scopes.
- `context_type` lays out the Context once: the base members, then every `#add_context` sorted by member name, so the layout depends on which declarations exist, not on load order. Two builds of the same modules (a program and its hot-reload library) agree. A `#add_context` met after compile-time code used the Context is appended by `extend_context`, which keeps earlier offsets and grows the compile-time context in place.
- Queue scope items with `push_pending`/`push_import`, never directly.
- Import search: `<main file dir>/modules`, `-I` directories, then the stdlib; `<importing file dir>/modules` is tried first.
- An item that fails mid-lowering is retried; if the program fails first, the error carries the deferred item's error as a note.

### Declarations

- `#run`, `#assert` and constant initialisers are checked in a thunk scope one level deeper, so a runtime local is an error.
- A parameter or result type that mentions an earlier parameter is checked with the parameters in a scratch scope.
- Every top-level non-polymorphic struct is laid out at the end (`check_declared_structs`), so `a: Missing;` is reported whether or not the struct is used.

### Calls and polymorphism

`calls/` is split by phase: `mod.rs` ranks candidates, `infer.rs` binds `$T`, `baking.rs` builds baked values, `emit.rs` lowers the chosen call.

- Implicit conversions are classified once, in `sema/convert/classify.rs`: `classify(from, facts, to)` returns a `Conversion` (or none), whose `cost()` ranks overloads, whose variant `coerce` emits code for, and whose existence `convert_const` and the other callers of `implicit_cost` ask. A new implicit conversion is one variant there.
- Overload ties: equal conversion cost prefers non-polymorphic procedures, then more constrained patterns (`*$T` beats `$T`).
- `null` binds a type variable only when no other argument does.
- Baked variadics (`$types: ..Type`) become one constant `[] T`, deduplicated by contents. Instance keys include a constant view's relocation targets.
- `$$x` auto-bakes: a constant argument selects a cached variant.
- `type_of(poly_proc)` gives a procedure type for inspection only; a polymorphic struct used as a value is a template, never a layout.

### Operators, macros, loops

- `a op= b` calls `operator op=`; `x[i]` tries `operator []`, then `operator *[]`.
- Constants in a macro body exist once per expansion. A constant macro argument the macro never writes stays a typed constant so `#if n <= 1` works in recursive macros.
- `#insert (break=..., continue=...)` runs the replacement at the insertion site.
- `check_for` lowers loops rotated: a range loop tests `it` against the bound before stepping (so a bound at the type's limit cannot wrap); an array loop reloads the count each step.

### Unreachable code

The editor fades code that cannot run, and batch compiles warn after `return`, `break` and `continue`. The walk is `reachability.rs`; value knowledge comes from editor facts (`ide/values.rs`, `ide/interval.rs`), so a batch compile decides by jumps alone.

- Each integer or bool expression gets an `Interval` from its type, constants and arithmetic. Unknown must stay "no information", never a guess.
- Dead: code after an exit, a branch whose condition has one value, an infinite loop's tail. A polymorphic body is walked per instance and shown dead only if dead in all.
- `ide/never_returns.rs` finds procedures that never return by fixed point.
- In an editor analysis the ruled-out branch is still checked so hover works there; its errors are dropped.

### Constants versus variables

Only `::` and `: T :` declarations name constants. A `:=` or `: T =` variable never does, even when its initializer folds.

```jai
G := 4;
A :: G;          // error: constant declaration needs a constant value, but `G` is a variable
```

- Contexts that need a constant (`#if` conditions, `::` values, array sizes, enum values, `$` arguments, `#insert` operands) go through `eval_const` in `sema/decls.rs`. Reading a global variable there is an error.
- Exempt on purpose: `#run` bodies, `#assert`, global initializers (`eval_const_or_run`), `type_of`/`size_of` operands, and address-of (`*G`, `*G.field`).
- A new constant context calls `eval_const`, or `eval_const_as` with its own wording. A context that may read variables at compile time uses `eval_const_or_run`. Test: `crates/jaic/tests/cleanroom_variable_constness.rs`.

### Standard-library index

`sema/stdlib_index.rs` is a process-wide index of what the standard library's modules declare, so the "import it" help for an unknown name or operator (`sema/suggestions.rs`, its only user) is a lookup instead of parsing the whole library.

- `StdlibIndex::shared(fs, stdlib_root)` reuses an index from an earlier compile while it is still current, else builds one. Up to four are kept. The stdlib folder comes from `Options::stdlib_root()`.
- A module's files are its folder's `.jai` files and those of the private modules it re-exports with `using Name :: #import "internal/...";` (`POSIX` and its parts), so the help names the public module for a name a private one declares.
- Build: lists modules (`prelude`, `Preload`, `Runtime_Support` excluded), then line-scans each `.jai` file (skipping `tests`, `examples`, `modules`) for top-level declarations, `operator` declarations, and `#import`s used for ranking. A name found by the scan is confirmed by parsing its file once, which decides what is really exported (`#scope_export`, `#scope_module`, top-level `#if`).
- Per compile, `StdlibView` drops the preloaded module. `Compiler::imports_declaring*` rank results (project imports first, then stdlib importers, `Extensions/` last) and cap them at `MAX_IMPORTS`.
- Invalidation: every path the build asked the file system about is recorded with its `FileSystem::stamp` (size and mtime on disk, content hash for virtual and overlay files). The index is reused while all stamps match. A `FileSystem` returning `None` for stamps gets no sharing, so a wrapper should forward `stamp` and include whatever it overlays.
- A new fact about modules goes in `add_file`: keep the scan cheap and parse lazily like `file_exports`. Answers stay per module (a union over its files): declarations outside `#scope_file`, names of letters, digits and `_`, operators without blanks or `::`.

### Pending and deferred work

- Resolving an undefined `#placeholder` makes dependent items wait and retry at the next settle, since a metaprogram may define it later.
- A contextual type probe (`probing_types`) expands macros without running their compile-time code. The procedures such an expansion reaches get a target but no queued body (`ProcInfo::probed_body`); `queue_probed_body` queues it when the program uses the procedure. Otherwise the body of an abandoned expansion's anonymous procedure is checked outside the macro and reports names the expansion would have declared.
- `drain_bodies_lenient` lowers what it can before a thunk runs; a body that failed, including one whose compile-time code trapped, is skipped until `lower_epoch` moves, so its `#insert`s do not run again on every call; `drain_bodies` retries failures while any progress is made, then reports the first error.
- The parser keeps how a literal was spelled; sema carries it on the constant for messages.
- A bare name where an enum is wanted is the member of that enum when no declaration in scope (`using` entries included) has the name. `check_expr` rewrites an identifier checked against an enum type to `.NAME` (`bare_member_expr`); `check_call` does the same for the arguments of a call and `check_binary` for the operands of comparisons and `| & ^`, where overloads or the other operand decide the type. A rewritten expression has the span of the name for both the expression and its member, which `check_inferred_member` reads as "bare": a name that is no member of the type it gets is then an unknown identifier, and the error names an enum that has the member.

## Changing sema

- Per-module state goes on `Module`. Anything needed before compile-time code runs belongs in the plain pass of `expand_all`, which must stay free of calls.
- New operator forms go next to `try_operator_assign`; `#modify` features in `run_modify_block`; a binary-operator rule in the `check_binary` phase it belongs to.
- `StructInfo::fields` is an `Rc<[Field]>`: clone it to walk fields while calling `&mut self` methods.
- A new condition form for unreachability needs a rule in both `compute_ainfo` and `IdeFacts::eval`.
- Tests: `tests/compiler/regressions/` (`module-member-resolution.jai`, ...), `tests/spec/` (`modify.jai`) and `tests/corpus/negative/`.

## Related code

The parser, `consteval.rs`, `structs.rs`, `interp`, `calls/`.
