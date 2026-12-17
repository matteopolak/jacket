# Changing argdef

Notes for changing the code behind [argdef](../../tools/argdef.md).

- A new option is a new field. See [the jaic command line](cli.md#adding-an-option).
- A new kind of value is a `FromArg` impl (`FromOsArg` for an `os` option) or a `parse` function.
- A new attribute key is a field of `Arg` in `crates/argdef-derive/src/lib.rs` and, if the parser needs it, of `Opt` in `crates/argdef/src/spec.rs`.
- Tests are in `crates/argdef/tests/args.rs`: a struct shaped like jaic's, with the parsing, help and completions output they must produce.

`jacket` itself is parsed by `clap`, not `argdef`: its commands are subcommands, which `argdef` does not model.

The crates are `crates/argdef` and `crates/argdef-derive`. `argdef-derive` uses `syn`, `quote` and `proc-macro2`, which `serde_derive` already brings in. `argdef` has no other dependency. `jacket completions` adds `clap_complete`.
