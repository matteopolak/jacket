//! Command-line options declared as a struct.
//!
//! ```
//! use argdef::Args;
//!
//! /// demo: a tool
//! #[derive(Args, Default)]
//! #[args(name = "demo", usage = "demo [options] file")]
//! struct Demo {
//!     /// print more
//!     #[arg(name = "-verbose", section = "Options")]
//!     verbose: bool,
//!     /// the output file
//!     #[arg(name = "-out", value = "file", needs = "a file name")]
//!     out: Option<String>,
//!     #[arg(positional)]
//!     files: Vec<String>,
//! }
//!
//! let args = ["-verbose", "-out=a.txt", "in.txt"].map(String::from);
//! let demo = Demo::parse(&args).unwrap();
//! assert!(demo.verbose && demo.out.as_deref() == Some("a.txt") && demo.files == ["in.txt"]);
//! ```
//!
//! Every option is one field with an `#[arg(...)]` attribute; its doc comment is its help.
//! Options are spelt as written (`-check`, `--color`), so single-dash long flags work.
//!
//! Field type decides what an option takes: `bool` is a switch, `Option<T>` a value stored when
//! given, `Vec<T>` a repeatable value, any other `T` a value assigned. A value type is read with
//! [`FromArg`], or with `parse = path` (`fn(&str, &str) -> Result<T, Error>`, option name then
//! text).
//!
//! `#[arg(...)]` keys: `name` and `alias` (spellings; only names are suggested and listed),
//! `value` (placeholder in help), `needs` (what a missing value should have been), `synopsis`
//! (the help label, replacing the spellings), `help` (replaces the doc comment), `section`,
//! `hint = "file"|"dir"` (completion; an empty value is then a missing one), `tag` (a label [`Spec::scan`] reports), `set = expr`
//! (a switch that stores `expr`), `conflict = "message"` (with `set` on an `Option` field: two
//! different constants are refused), `skip` (a field that is not an option), `with = path` (`fn(&mut Struct, &str, &str) -> Result<(),
//! Error>` stores a value itself), `os` (the value is kept as the OS gave it, for an `OsString` or `PathBuf` field: `FromOsArg`), `attached` (a short option may be glued to its value:
//! `-Dwarnings`), `bare` (the value is optional and only inline: `-name` alone gives an empty one, `-name=x` gives `x`), `hidden` (accepted, not listed), `exit` (stop parsing there), `positional`
//! (`Vec<String>`), `rest = "-"` with `until = "--"` (`Option<Vec<String>>`: everything after the
//! marker), `group = "+"` (`Vec<impl Group>`: `+Name` and the arguments after it) and `flatten`
//! (the fields of another [`Args`] struct). A field may carry several `#[arg]`s, each a spelling
//! group of its own; the doc comment goes to the first.
//!
//! The struct's doc comment is the tool's one-line description (first line) and a longer
//! paragraph; `#[args(name, version, usage, sections)]` add the rest of the help.
//!
//! `argdef` declares a tool's command-line options as one struct. Parsing, `-help`, "did you mean" suggestions, shell completions and the inspection `jacket` does of a compiler command line all read that struct. `jaic` uses it: its options are the fields of `jaic_cli_args::cli::Cli`.
//!
//! ## Declaring options
//!
//! `#[derive(Args)]` turns each field with an `#[arg(...)]` into an option (spellings, kind, value name, help, section, tag). `Args::spec()` collects the options. `Args::parse(&args)` walks the arguments against that spec and stores each value into its field.
//!
//! ```rust,ignore
//! use argdef::Args;
//!
//! /// demo: a tool
//! #[derive(Args, Default)]
//! #[args(name = "demo", usage = "demo [options] file", sections = ["Options"])]
//! struct Demo {
//!     /// print more
//!     #[arg(name = "-verbose", section = "Options")]
//!     verbose: bool,
//!     /// the output file
//!     #[arg(name = "-out", value = "file", needs = "a file name", hint = "file")]
//!     out: Option<String>,
//!     #[arg(positional)]
//!     files: Vec<String>,
//! }
//! ```
//! Spelling:
//!
//! - Options are spelt as written: `-check`, `--color`.
//! - A value goes after a space or an `=`. `attached` also accepts `-Dwarnings`.
//!
//! What an option takes depends on the field type:
//!
//! - `bool` is a switch.
//! - `Option<T>` stores a value.
//! - `Vec<T>` repeats.
//! - Any other `T` is assigned.
//! - `T` is read with `FromArg` (`String`, `PathBuf`, integers, `Shell`), or with `parse = path`.
//!
//! Attribute keys:
//!
//! - `with = path` stores a value in any way a function can. `-A`, `-W` and `-D` all push to one list.
//! - `set = expr` makes a switch that stores a constant. `conflict = "..."` rejects two different constants.
//! - `skip` marks a field that is not an option.
//! - `os` keeps a value as the OS gave it (`OsString`, `PathBuf`, read with `FromOsArg`). `Args::parse` takes any `AsRef<OsStr>` arguments. A non-UTF-8 argument anywhere but an `os` option's value is an error.
//! - `group = "+"` collects `+Name` and the arguments after it up to the next marker.
//! - `rest = "-"` with `until = "--"` collects everything after a marker. A marker seen with nothing after it still yields `Some(vec![])`.
//! - `exit` stops parsing at that option (`-help`, `-version`).
//!
//! Errors carry a kind (`Unknown`, `Missing`, `Invalid`), so the tool words its own message.
//!
//! The derive refuses these, with the error on the attribute:
//!
//! - an option with no `name`
//! - `conflict` without `set` on an `Option` field
//! - one spelling on two options
//! - generic structs
//! - a `positional` that is not `Vec<String>`
//! - a `rest` that is not `Option<Vec<String>>`
//! - an unknown key in `#[args(...)]`, with a message that names it
//!
//! `crates/argdef-derive` tests each.
//!
//! `Spec::scan` reads only the options of an argument list, without storing them, up to the first marker. Tools that inspect a command line (`jacket`) use it and pick options by `tag`.
//!
//! ## Help
//!
//! The struct's doc comment is the title (its first line) and a paragraph. A field's doc comment is its help. Further lines are indented under the first.
//!
//! Fields are listed under `section = "..."`. A later field without one inherits the previous section. `sections = [...]` in `#[args]` fixes the order.
//!
//! `Spec::help()` returns the pieces, so the tool can add sections and paragraphs before `render(color)`. `jaic` adds its environment variables and exit statuses this way.
//!
//! Headings and flags are bold in colour. `jaic` decides colour with `jaic::render::detect_with` on standard output, so `NO_COLOR`, `FORCE_COLOR`, `CLICOLOR_FORCE`, `--color` and `-no_color` apply as they do to diagnostics.
//!
//! ## Completions
//!
//! `Spec::completions(Shell::Bash | Zsh | Fish)` writes a script for the options that are not `hidden`. A value option with `hint = "file"` or `"dir"` completes paths.
//!
//! ```sh
//! jaic -completions <shell>                    # jaic's
//! jacket completions <shell>                   # jacket's own (made by clap_complete)
//! jacket completions <shell> --tool jaic       # jaic's
//! ```
mod complete;
mod error;
mod help;
pub mod os_text;
mod parse;
mod spec;

pub use argdef_derive::Args;
pub use complete::Shell;
pub use error::{Error, ErrorKind};
pub use help::{Help, Row};
pub use spec::{Args, FromArg, FromOsArg, Group, Input, Kind, Meta, Opt, Scan, Spec, Token};
