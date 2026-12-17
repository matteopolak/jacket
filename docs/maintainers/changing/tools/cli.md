# Changing The `jaic` command line

Notes for changing the code behind [The `jaic` command line](../../../tools/cli.md).

## Adding an option

The colour rule is `color_with` in `crates/jaic-syntax/src/render.rs`, which `jacket toolchain add` uses too. The progress code is `crates/jaic/src/progress.rs`.

Options are the fields of `Cli` (`crates/jaic-cli-args/src/cli.rs`, and `Tuning` in `tuning.rs`), declared with [`argdef`](../../tools/argdef.md). The doc comment on a field is its `-help` line, so the struct drives parsing, "did you mean" suggestions, `-name=value` splitting, help and shell completions. To add one:

1. Add a field with an attribute. The section it is listed under is the nearest `section = ...` above it.

   ```rust
   /// generate code as one module instead of several
   #[arg(name = "-no_split")]
   pub no_split: bool,
   ```

   A value option has a type that is not `bool` (`Option<PathBuf>`, `Vec<String>`) and says what it needs: `#[arg(name = "-exe", value = "name", needs = "an executable name")]`. A field without a doc comment is accepted but not listed. `hidden` does the same on purpose. `alias = "..."` adds spellings that are never suggested.
2. Checks involving several options go in `Cli::finish`.

Tests are in `crates/jaic-cli/tests/` (`cli.rs`, `diagnostics.rs`, `native.rs`).
