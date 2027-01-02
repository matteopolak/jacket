# How Extensions are organized

`stdlib/Extensions/` holds what jaic builds its own way, including replacements for areas of the public stdlib. New public API goes there and nowhere else, since the public stdlib keeps its names and signatures.

## Rules for a module

- It covers its area completely, so code using it doesn't also import the public `File`, `File_Utilities` or `String` for the same job.
- Names, signatures and layout are our own rather than copied.
- It offers few entry points with right defaults: whole-file writes replace atomically, listings are sorted, text is UTF-8.
- It returns failures as values and builds on the operating system or `Basic` rather than wrapping the public `File` or `String`.
- `free` releases memory now, and `close` shuts down a live or reusable resource.
- Tests take a scratch folder from `Extensions/File`'s temp folders and delete it.

## The area replacements

| Area | Module | Page |
| --- | --- | --- |
| Files, folders, paths | `File` | [file](../../extensions/file.md) |
| Hashing and checksums | `Digest` | [digest](../../extensions/digest.md) |
| Strings and bytes | `Text` | [text](../../extensions/text.md) |
| Process and host | `System` | [system](../../extensions/system.md) |
| Time | `Time` | [time](../../extensions/time.md) |
| Hash tables | `Hash_Map` | [hash-map](../../extensions/hash-map.md) |
| Sockets and async I/O | `Io` | [io-engine](../../extensions/io-engine.md) |

`Uuid`, `Postgres` and `Hash_Map` use `Digest` for their hashes, and `Digest.digest_file` reads through `File`.

## Modules that stand alone

A module for one format, protocol, library or kind of work isn't part of a regrouping; the [index](../../extensions/README.md) lists them all.

## Moving an area

A move deletes the old module and moves every example, doc, test and doc comment that used it, removes the deleted names from `crates/jacket/src/doc/since.tsv`, updates `stdlib/Extensions/README.md` and adds a CHANGELOG line.
