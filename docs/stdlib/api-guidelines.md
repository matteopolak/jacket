# API guidelines for Extensions modules

Rules for the public surface of every module in `stdlib/Extensions`. A module follows them unless its doc comment says why not. The examples are short on purpose; each rule has one `Bad` and one `Good`.

## One line for the common case

The task most callers have takes one call, with no setup value and no option they must understand first. Everything else is reachable but never required.

```jai
// Bad: the caller picks a format and limit they do not care about.
image, ok, error := decode_png(data, DEFAULT_MAX_PIXELS);

// Good: the format comes from the bytes; limits have safe defaults.
image, error := decode_image(data);
```

A second call is justified only when the first cannot express the need. A format-specific entry point (`decode_png`) is not: the generic one dispatches.

## Defaults

A zero-value struct is a working, safe configuration. Write options so that `.{}` is what 90% of callers want, and give a field a non-zero default only when zero would be unsafe (a limit) or surprising.

```jai
// Bad: required fields; `.{}` fails.
Reader_Options :: struct { delimiter: u8; max_field_bytes: int; }

// Good: `.{}` works; limits are on by default.
Csv_Options :: struct {
    delimiter: u8 = #char ",";
    max_field_bytes: int = 1 << 20;
}
```

Limits on untrusted input are on by default and can be raised, never silently absent. Constants such as `DEFAULT_MAX_OUTPUT` are not part of the call; they are the default of a field.

## Options structs and parameters

Up to two parameters after the subject, each with an obvious meaning, stay parameters. Past that, or when a parameter is rarely set, move them into one `<Thing>_Options` struct passed last with a `.{}` default. Do not add a parameter to a procedure a second time as a new overload.

```jai
// Bad: five positionals, three of them rarely set.
deflate :: (data: [] u8, container: Container, level: s32, dictionary: [] u8, window_bits: int) -> [] u8;

// Good: the subject, then one options value.
deflate :: (data: [] u8, options := Deflate_Options.{}) -> [] u8;
```

Every field of an options struct must change behaviour a real caller needs. If nothing in the repository sets a field to a non-default value, remove it.

## No booleans that flip meaning

A `bool` parameter is allowed only when `false` means "the normal thing" and `true` adds one clearly named behaviour, and the call site reads without the declaration. Otherwise use an enum.

```jai
// Bad: what does `false` do at the call site?
rotate_90(image, false);
close(stream, true);

// Good: the call says it.
rotate(image, .COUNTERCLOCKWISE_90);
close(stream, .IMMEDIATE);
```

Never use a flag that changes the return type or the ownership of the result (`gltf_write(asset, binary)` returns different data; `borrow` changes who frees a row). Make two procedures or two types.

## Types that cannot be wrong

- Closed sets are enums, never integer constants or `enum_flags` over a loose `u32`. Use `enum_flags` only for sets a caller combines.
- Units and handles get their own type. `Timestamp`, `Signed_Duration` and `Handle` are `struct`s or `#type,distinct`, not `s64`.
- A function that needs a non-empty or validated value takes a type that has been validated, not a raw `string` it re-checks.
- A value that has a "not set" state uses an explicit marker the reader can see (`Optional`, a `present: bool` result), not a magic number such as `-1`.

```jai
// Bad: any int is accepted; -1 means "all".
read_entry :: (a: *Archive, index: s64);
decode_ico :: (data: [] u8, entry: s64 = -1) -> Image, bool, string;

// Good: the unset state is a name.
decode_ico :: (data: [] u8, entry := Ico_Entry.LARGEST) -> Image, Image_Error;
```

## Errors

One shape across all modules:

1. A procedure that can fail for more than one reason returns its value followed by a module error struct: `value, Thing_Error`.
2. The error struct has `kind: Thing_Error_Kind` (the zero value `.NONE` means success), `message: string`, and a position field (`offset`, `line`) when the input has one. It owns nothing: `message` is a literal or lives in temporary storage until the next reset, so no `free_error` exists.
3. A procedure with exactly one way to fail, such as a lookup, a small parse or a try-operation, returns `value, bool` where the bool is `ok` or `found`.
4. Never return both a `bool` and an error, and never an `ok: bool, error: string` pair; that is two answers to one question.
5. Every error struct has `error_text(error) -> string` that renders a one-line message.
6. Programmer mistakes (an index out of range, a freed handle) are `assert`s with a message, not error values.

```jai
// Bad: three ways to say "it failed".
inflate :: (data: [] u8) -> output: [] u8, ok: bool, error: string;
compile :: (pattern: string) -> Regex, ok: bool, Error;

// Good: one answer, one shape.
inflate :: (data: [] u8, options := Inflate_Options.{}) -> [] u8, Deflate_Error;
compile :: (pattern: string, options := Regex_Options.{}) -> Regex, Regex_Error;
```

On failure the other results are zero values and own nothing, so the caller needs no cleanup on the error path.

## Ownership and allocators

- A procedure that returns memory allocates it with `context.allocator`. It takes no `allocator` parameter; callers write `foo(x,, allocator)`.
- The exception is a value that stores its allocator for later use (an arena, a container, a reader that grows). It takes one `allocator := context.allocator` on its `init` and nowhere else.
- Results that borrow from the input or from the receiver say so in the doc comment, with the lifetime ("valid until the next call", "valid while `input` lives"). A borrowing result is a distinct type or a plain slice, never a type that sometimes owns.
- Results in temporary storage are allowed only for text and short-lived views, named in the comment, and never for something a caller would store.
- Every type that owns memory is released with `free`, overloaded on the type and declared next to it; the types of a format module (`Json_Value`, `Toml_Document`, `Csv_Record`, decoded structs) are released with its `free_<format>` instead. Do not invent `free_thing`, `thing_free`, `release_thing`, `destroy_thing`, `deinit` or `fini`. Use `close` only for an OS resource where closing can fail or flush and so returns a value. See [common verbs](#common-verbs).
- `init` and `free` come in pairs and `init` never returns a bool that callers can ignore; return an error.
- A zero-value struct can be passed to `free` safely, and `free` leaves the value zeroed so a second call is harmless.

```jai
// Format modules: one release procedure named for the format, and no `free` overload.
free_json(*value);   free_toml(*doc);   free_csv(*record);

// Other types: one verb, overloaded next to each type.
free(*asset);   free(*image);
```

A `free` overload at module scope hides Basic's `free(*void)` for callers that import the module, so a format module (one that defines `free_<module>`) does not declare one. `tools/ci/check_format_free.py` checks that.

## Common verbs

Every module that has the operation overloads these verbs on its own types, so callers learn each once. The overload sits next to the type.

| Verb | Meaning |
| --- | --- |
| `free(*value)` | Releases everything the value owns and zeroes it. The memory is gone when it returns. |
| `close(*value)` | Shuts down a live or reusable resource: a pool that waits for borrowed connections, a listener, a server, a connection. Its memory may be released later. A resource that needs both gets `close`, then `free`. |
| `copy(value)` | A deep copy that owns its memory; the caller frees it. A shallow, borrowing copy is a plain assignment. |
| `to_string(value)` | The value as text, in `context.allocator`. |
| `append(*builder, value)` | Writes the text form to a `String_Builder`; `to_string` is `append` into a fresh builder. |

Each overload must not collide with the one `Basic` exports (`free :: (memory: *void)`). A call resolves to the best match, and a polymorphic pointer parameter ranks below `*void`, so the wrong overload is chosen without any diagnostic. Checked with jaic:

| Parameter shape of `free` | Result |
| --- | --- |
| `(v: Value)`, a concrete struct by value | Safe. |
| `(v: *Value)`, a concrete struct pointer | Safe; `free(null)` binds to it too, so handle null. |
| `(v: *Box)`, the bare name of a polymorphic struct | Safe; matches every instance. |
| `(v: Box($T))`, a polymorphic struct by value | Safe, but it cannot zero the caller's copy; prefer `*Box`. |
| `(v: [] Value)`, `(v: *[..] Value)` with a concrete element | Safe. |
| `(v: *$T)`, `(v: *Box($T))`, `(v: *$B/Box)` | Wrong: `free(*x)` calls Basic's `free(*void)` on a struct and aborts. Do not write. |
| `(s: string)`, `(v: [] $T)`, `(v: *[..] $T)` | Rejected with `declaration-hides-import`. Name the container type instead of a bare slice. |

Check a new overload with a one-line call to `free` on an instance of every type it covers, and add that to the module's tests. The same applies to `copy` and `to_string` if `Basic` gains a match.

## Naming

- Names are verbs for actions and nouns for values and types: `parse`, `encode`, `find`, `next`, `contains`; `Reader`, `Options`, `Error`.
- Code imports a module into its own scope, so names must not collide with `Basic`, `Math` or `String`. Prefix a type with the module noun only when the bare name is generic (`Csv_Reader`, not `Reader`; `Regex_Error`, not `Error`). Procedures whose first argument is a module type take the bare verb: `next(*reader)`, not `csv_next(*reader)`. A procedure with no module-typed argument takes the noun (`parse_uuid(text)`).
- Same name, same meaning, across modules: `parse` reads text into a value, `format` writes it, `encode`/`decode` is for bytes, `read`/`write` is for I/O, `find` returns an index or a pointer to a match, `contains` returns a `bool`.
- No `_ex`, `_new`, `_with`, `_v2` or `_sync` variants, and no per-type release names (`free_json`, `gltf_free`). If the short form is not enough, it takes an options struct.
- Do not provide the same operation under two names, or one operation per container format when one that dispatches would do (`decode_png`, `decode_bmp` and `decode_image`).
- Abbreviations are the ones in the language reference (`ptr` is not one). `Caps_Version_String` style constants are not API.

## Iteration

Where a module yields a sequence, give the type a `for_expansion` so `for x: thing` works, with `it_index` and `it` as usual. Do not require a callback, and do not hand-roll `next`-until-false as the only form. A `next` procedure may exist as the lower layer.

```jai
// Bad: callback and untyped data pointer.
walk(tree, callback, *state);

// Good: the language's own loop.
for node: tree { ... }
```

A callback with `data: *void` is the last resort, for plugging into a C interface or an event system whose lifetime outlives the call. When used, offer a typed overload with `$T`.

## No public internals

The public surface is what a caller can use, not what the module needed. Everything else goes under `#scope_module` (shared by the module's files) or `#scope_file`.

- State a module keeps for itself is not a mutable global (`json_use_simd`, `json_index_stats`).
- Code that generated code calls belongs in a named sub-namespace (`Json.Codegen`), not beside the entry points.
- Helper procedures, tables, constants and parse tokens used by one file are `#scope_file`; used by several files of one module, `#scope_module`.
- Struct fields that a caller must not touch are not documented as "private" in a comment; put the state in a type the caller only holds (`*Pool`) or mark the fields by a leading note and an accessor.
- A module that is a thin foreign binding keeps its declarations in a generated file and its hand-written API in a separate one.

Check: list the declarations before the first `#scope_*` line of each file. Each one should be something a user types.

## `#scope_file` hygiene

- Put `#scope_file` immediately after the last public declaration of a file, and keep helpers below it. Do not intersperse.
- Use `#scope_module` only for what other files of the same module call. If a helper is used by one file, it is file scope.
- Imports of other modules go below the scope marker, so the module's own imports do not become part of its surface.
- Loading a file after `#scope_module` makes its declarations module-private; say so in the `#load` line's comment.

## Doc comments and examples

Every public procedure, type and constant has a comment that says what it does, in one or two sentences, and every public procedure has a checked example showing the common call. The comment states what a caller needs and cannot see from the signature: what it borrows, what it allocates, what failure looks like, and any limit.

```jai
// Splits `text` at each match of `re`. The pieces are slices of `text`; only the returned array
// is allocated with `context.allocator`.
//
// ```jai
// parts := split(*re, "a1b22c");
// defer array_free(parts);
// assert(parts.count == 3);
// ```
split :: (re: *Regex, text: string) -> [..] string
```

The examples run as tests (see [doc comments](doc-comments.md)). A comment that restates the name ("Parses the thing") is removed or replaced with the fact it omits.

## Design principles behind the rules

These are the ideas the rules above come from, in the form that applies to Jai. Only ideas that make an API simpler, more direct and harder to misuse are taken. Class hierarchies, getter and setter pairs, policy or template-parameter configuration and exception-style error flow are left out: they add abstraction without removing a way to go wrong. `Extensions/Time` (modelled on the `jiff` crate) is the reference for the target quality.

- Deep modules. A module is good when a small surface hides a lot of work (Ousterhout). Count what a caller must learn, not what the module can do. A procedure per format, per mode or per flag makes a shallow module.
- Granularity. Offer the one-call form and the lower layers it is built from, so a caller can drop down without rewriting (Muratori). Do not force a retained, stateful object where a plain function over the caller's data works, and do not make the caller own bookkeeping the module could keep.
- Easy to use, hard to misuse. The obvious call is the correct one; a wrong call fails to compile or asserts immediately (Sutter, Bloch, Chen). Take distinct types for different things, put the required argument first, and avoid two parameters of the same type next to each other.
- One way to do each thing. Overlapping entry points (`inflate`, `inflate_complete`, `inflate_sync`) cost every reader a comparison and every maintainer a divergence (Go proverbs, Pike).
- Names carry the contract. A name that needs a comment to explain its failure mode or ownership is the wrong name (Rust API Guidelines, Bloch). Same concept, same name, in every module.
- Make decisions once, in the module. A choice the caller never varies does not become a parameter or a type parameter. Defaults are a decision the author takes on the caller's behalf.
- Errors are values with structure. Return what failed and where, in one shape, so callers can compose calls and handle failures in one place (Revzin on error handling and composition, BurntSushi on `regex` and `csv` errors, dtolnay on `anyhow` and `thiserror`: one library error type, with a source and a message).
- Allocation is visible. A procedure that allocates says so, and the caller picks the allocator through `context` (Zig's explicit allocators). Returned borrows state their lifetime.
- Single-header habits (Barrett, stb): no setup step, no global init, no dependencies beyond what is used, sensible defaults, one include. A module that needs a call before its first use has a hidden state to remove.
- Plan for change. Keep the public surface small because everything public is hard to remove (Winters on API evolution). Breaking a name is allowed here, but a rename that touches fifty call sites is still avoidable by choosing the name once.
- Composability. A return value should feed the next call without adapter code: tuples that must be unpacked and re-packed, out-parameters and callbacks with `*void` all block this (Revzin on APIs that compose). Prefer `for_expansion` and plain return values.
- Misuse is the API's fault. If a documented example is easy to write wrong, the API changes, not the comment (Chen).

## Sources

- Rust API Guidelines, rust-lang.github.io/api-guidelines: naming, predictability, flexibility, type safety, necessities.
- Andrew Gallant (BurntSushi), blog.burntsushi.net: design of `regex`, `csv`, `walkdir`, and "Rust error handling".
- Alex Kladov (matklad), matklad.github.io: API design, errors and the "Study of std::io::Error".
- David Tolnay, `serde`, `anyhow`, `thiserror`, `syn` documentation: one error type, derive-driven codecs.
- Casey Muratori, "Designing and Evaluating Reusable Components" (2004): granularity, redundancy, flow control, no forced retained mode.
- Sean Barrett, stb libraries and "Single-file public domain libraries" notes (github.com/nothings/stb).
- Rob Pike, "Go Proverbs" and "Simplicity is Complicated" (dotGo 2015).
- Zig standard library conventions: explicit allocators, `deinit`, error unions (ziglang.org/documentation).
- Joshua Bloch, "How to Design a Good API and Why it Matters" (Google Tech Talk, 2007).
- John Ousterhout, "A Philosophy of Software Design": deep modules, define errors out of existence.
- Barry Revzin, brevzin.github.io: ranges, structured bindings, error handling, why APIs compose or do not.
- Raymond Chen, "The Old New Thing" (devblogs.microsoft.com/oldnewthing): API misuse and compatibility.
- Scott Meyers, "Make interfaces easy to use correctly and hard to use incorrectly" (Effective C++, item 18); Herb Sutter, "Guru of the Week" (herbsutter.com).
- Titus Winters, "Software Engineering at Google" (API evolution) and CppCon talks on API stability.

## Review checklist

1. Can the common task be done in one call with no setup?
2. Does `.{}` work for every options struct?
3. Is there one error shape, and is every owning type released by an overload of `free` that really frees, and every live resource shut down by `close`?
4. Is every parameter, field and overload used by something real?
5. Does every public name read well after `#import`, and none of them appear in a module's private files?
6. Would a reader know, from the comment alone, who frees what and how long a borrow lasts?
