# Args

`Extensions/Args` is a typed command-line parser generated at compile time, in the spirit of clap derive. Declare a struct whose fields are the options and refine them with notes. `Args.parse` returns the filled struct, handles `--help` and `--version`, reports bad input with a usage hint (exit code 2) and prints shell completions. [`jaifmt`](../tools/jaifmt.md) uses it.

```jai
Args :: #import "Extensions/Args";

Cli :: struct {
    paths:   [..] string; @positional
    check:   bool;        @short=c
    jobs:    int = 4;     @short=j @env=TOOL_JOBS @range(1,64)
    verbose: u8;          @short=v @count
}

HELP :: Args.Help(Cli).{
    about = "Does things to files.", version = "1.0.0",
    paths = "Files to process", check = "Only report", jobs = "Parallel jobs",
    verbose = "Say more (repeat for more)",
};

main :: () {
    cli, set := Args.parse(Cli, HELP);   // set.jobs: given by flag or env
}
```

## Compared with Command_Line

The standard library's `Command_Line` fills a struct from the arguments and returns whether that worked. Args reports what was wrong and covers more of a command line.

| Feature | Command_Line | Extensions/Args |
| --- | --- | --- |
| Failure | `success = false`; nothing says why | an `Error` with a kind, a message, the usage and the nearest known name |
| Option names | the field name | the field name, plus `@short` and `@env` |
| Value checks | the field type | the field type, `@range` and `@required` |
| Relations between options | none | `@conflicts` and `@requires` |
| Subcommands | no | `@subcommand` |
| Help, version and shell completions | a list of the options | `--help`, `--version`, and completions for several shells |

## Using the parser

- `Args.parse` prints errors and exits. `try_parse` never prints or exits; it returns an `Error` with a `kind` and a `suggestion` naming the nearest valid name.
- Range checks come from the field type, so `u8` rejects 256.
- Mark an enum field `@subcommand` for subcommands. Each enum case selects the struct field of the matching name, so `REMOTE_ADD` picks `remote_add`, typed as `remote-add`. A command with subcommands takes no positionals.
- Bad notes, duplicate names and unsupported types are compile errors that name the field. A missing help string is a warning.
- Help and error colour follow `NO_COLOR`, `FORCE_COLOR`, `CLICOLOR_FORCE` and `TERM=dumb`, and is otherwise on when the stream is a terminal.

## Generated parsing code

`Args.parse` is an `#insert` of text that `generate.jai` produces at compile time. It reads fields and notes through `type_info`, validates them and writes plain Jai with one procedure per option, so nothing reflects while parsing.

- `runtime.jai` holds the shared token loop that calls those procedures and converts values.
- Help and completions render from a `Command_Spec` tree built by a second generated procedure.

## Changing it

- New note: read it in `read_field`, validate it in `analyze`, emit it in `generate_command`, and show it in `generate_description` and `render.jai`. Add a negative fixture `tests/corpus/negative/args-*.jai` (with a manifest entry) and a case in `tests/parse.jai`.
- New field type: add it to `classify_scalar`, then `store_value` in `runtime.jai`.
- After an intended help change, regenerate the goldens: `jaic stdlib/Extensions/Args/tests/fixtures/bless.jai -interp > stdlib/Extensions/Args/tests/fixtures/golden.jai`.
- Generated code cannot use `%` inside a `print` format.
- Unquoted generator names become identifiers, and notes are whitespace-delimited and never quoted.
