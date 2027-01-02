# API guidelines for Extensions modules

These rules cover the public surface of every module in `stdlib/Extensions`. A module follows them unless its doc comment says why not. The aim is an API that is small, obvious to call and hard to misuse, and `Extensions/Time` is the module to compare with.

## One call for the common case

The task most callers have takes one call, with no setup and no option they must understand first. Everything else is reachable but never required. Offer a second entry point only when the first cannot express the need, so one procedure that detects the image format replaces a procedure per format.

```jai
// Bad: the caller picks a format and a limit they do not care about.
image, ok, error := decode_png(data, DEFAULT_MAX_PIXELS);

// Good: the format comes from the bytes, and the limits have safe defaults.
image, error := decode_image(data);
```

Offer the lower layers that call is built from too, so a caller can drop down without rewriting.

## Options and parameters

Up to two parameters after the subject, each with an obvious meaning, stay parameters. Past that, or when one is rarely set, they go in a `<Thing>_Options` struct passed last with a `.{}` default. `.{}` works and is what most callers want. A field has a non-zero default only when zero would be unsafe or surprising, and limits on untrusted input are on by default. Remove a field that nothing ever changes.

```jai
Csv_Options :: struct {
    delimiter: u8 = #char ",";
    max_field_bytes: int = 1 << 20;
}
```

Take a `bool` parameter only when `false` is the normal thing and the call reads without the declaration. Otherwise use an enum. Never use a flag that changes the type or the ownership of the result; write two procedures.

```jai
// Bad: what does `true` do here?
close(stream, true);

// Good:
close(stream, .IMMEDIATE);
```

## Types

- Closed sets are enums, not integer constants. Use `enum_flags` only for sets a caller combines.
- Units and handles get their own types, such as `Timestamp` or a handle struct, not `s64`.
- A procedure that needs validated input takes a validated type, not a `string` it checks again.
- "Not set" is visible in the type or a name, never a magic number such as `-1`.

## Errors

- A procedure that can fail for more than one reason returns `value, Thing_Error`. The error has a `kind` enum whose zero value `.NONE` means success, a `message` and, when the input has one, a position. It owns nothing, and `error_text` renders it as one line.
- A procedure with exactly one way to fail, such as a lookup, returns `value, bool`.
- Never return both a `bool` and an error, or a `bool` and a message.
- On failure the other results are zero and own nothing, so the error path needs no cleanup.
- A programmer's mistake, such as an index out of range, is an `assert` with a message.

```jai
inflate :: (data: [] u8, options := Inflate_Options.{}) -> [] u8, Deflate_Error;
```

## Ownership

- Returned memory comes from `context.allocator`; there is no `allocator` parameter, since a caller writes `parse(text,, temp)`. A value that keeps its allocator, such as an arena or a growing reader, takes it once on `init`.
- A result that borrows from the input says so in its doc comment, with how long it stays valid. Temporary storage is only for short-lived text and views, and is named in the comment.
- `init` and `free` come in pairs. `free` accepts a zero value and leaves the value zeroed, so calling it twice is harmless.

## Common verbs

A module that has one of these operations overloads the verb on its own types, next to the type, so callers learn it once. Don't invent `free_thing`, `destroy_thing` or `deinit`.

| Verb | Meaning |
| --- | --- |
| `free(*value)` | Releases everything the value owns, now |
| `close(*value)` | Shuts down a live or reusable resource, such as a pool, server or connection. Something that needs both gets `close`, then `free` |
| `copy(value)` | A deep copy the caller frees |
| `to_string(value)` | The value as text, in `context.allocator` |
| `append(*builder, value)` | Writes that text to a `String_Builder` |

A format module (one with `free_<module>`, such as `free_json`) releases its types with that procedure and declares no `free` overload, because one at module scope would hide `Basic`'s `free(*void)` from importers. `tools/ci/check_format_free.py` checks this.

A `free` overload must not lose to `free :: (memory: *void)`. A polymorphic pointer parameter ranks below `*void`, so `Basic`'s version is chosen without a diagnostic.

| Parameter of `free` | Result |
| --- | --- |
| `Value`, `*Value`, `*Box` (a polymorphic struct's bare name), `[] Value`, `*[..] Value` | Safe. With `*Value`, `free(null)` reaches it, so handle null |
| `Box($T)` by value | Safe, but cannot zero the caller's copy |
| `*$T`, `*Box($T)`, `*$B/Box` | Wrong: `free(*x)` calls `free(*void)` and aborts |
| `string`, `[] $T`, `*[..] $T` | Rejected with `declaration-hides-import` |

Test each new overload on every type it covers, and do the same for `copy` and `to_string`.

## Names

- Verbs for actions, nouns for values and types. The same name means the same thing in every module: `parse` reads text, `format` writes it, `encode` and `decode` work on bytes, `read` and `write` do I/O.
- A caller imports the module into their own scope, so names must not collide with `Basic`, `Math` or `String`. Prefix a type only when the bare name is generic (`Csv_Reader`, `Regex_Error`).
- A procedure whose first argument is a module type takes the bare verb (`next(*reader)`); one without takes the noun (`parse_uuid`).
- No `_ex`, `_new` or `_v2` variants, and no second name for one operation. Take an options struct instead.

## Iteration

A type that yields a sequence has a `for_expansion`, so `for x: thing` works. A `next` procedure may sit underneath it. A callback with `data: *void` is only for C interfaces and event systems that outlive the call, and then has a typed overload.

## No public internals

The public surface is what a caller types. Everything else goes under `#scope_module` or, when one file uses it, `#scope_file`.

- Put `#scope_file` right after the file's last public declaration, and imports below the marker so they don't become part of the surface.
- A module keeps no mutable global as its own state.
- State a caller must not touch lives in a type the caller only holds, such as `*Pool`.
- A binding keeps generated declarations and the hand-written API in separate files.

## Doc comments

Every public declaration says what it does and what the signature doesn't show: what it borrows or allocates, how it fails and any limit. Every public procedure has an example, which runs as a test. See [doc comments](doc-comments.md).

## Review checklist

1. Can the common task be done in one call with no setup?
2. Does `.{}` work for every options struct?
3. Is there one error shape, and does every owning type have `free` and every live resource `close`?
4. Is every parameter, field and overload used by something?
5. Does every public name read well after `#import`?
6. Would a reader know from the comment who frees what and how long a borrow lasts?
