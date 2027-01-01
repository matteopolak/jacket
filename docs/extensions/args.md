# Args

`Extensions/Args` turns a struct into a command-line parser, in the manner of clap's derive. Every field is an option, notes on the fields refine it, and the parser is generated at compile time, so a mistake in the description is a compile error rather than something a user finds. [`jaifmt`](../tools/jaifmt.md) parses its own arguments with it.

The usual call is `cli, set := Args.parse(Cli, HELP)`, which reads the process's arguments, prints help or an error and exits when it should, and otherwise returns the filled struct. `try_parse` takes the arguments from you and never prints or exits, which is what the program below does so that one run can show several command lines:

```jai
#import "Basic";
Args :: #import "Extensions/Args";

Cli :: struct {
    paths:   [..] string; @Arg(positional, required)
    check:   bool;        @Arg(short="c", conflicts("write"))
    write:   bool;
    jobs:    int = 4;     @Arg(short="j", env="TOOL_JOBS", range(1, 64))
    verbose: u8;          @Arg(short="v", count)
    color:   Color;       @Arg(value="WHEN")
}
Color :: enum { AUTO; ALWAYS; NEVER; }

HELP :: Args.Help(Cli).{
    about = "Does things to files.", version = "1.0.0",
    paths = "Files to process", check = "Only report", write = "Rewrite the files", jobs = "Parallel jobs",
    verbose = "Say more (repeat for more)", color = "When to colour",
};

show :: (argv: [] string, environment: [] string = .[]) {
    cli, error, set := Args.try_parse(Cli, HELP, argv, environment);
    if error.kind != .NONE {
        print("%: %\n", error.kind, error.message);
        if error.suggestion print("  maybe %\n", error.suggestion);
        return;
    }
    print("% % jobs=% (%) verbose=% %\n", cli.paths, cli.check, cli.jobs, set.jobs, cli.verbose, cli.color);
}

main :: () {
    show(.["tool", "a.txt", "-cvv", "--jobs=8", "--color", "never"]);
    show(.["tool", "a.txt"], .["TOOL_JOBS=2"]);
    show(.["tool", "a.txt", "--jobs", "900"]);
    show(.["tool", "a.txt", "--chek"]);
    show(.["tool", "a.txt", "--check", "--write"]);
    show(.["tool"]);
    show(.["tool", "a.txt", "--", "-x"]);
    print("\n%", Args.help_text(Cli, HELP, "tool"));
}
```

```text
["a.txt"] true jobs=8 (true) verbose=2 NEVER
["a.txt"] false jobs=2 (true) verbose=0 AUTO
OUT_OF_RANGE: value `900` for `--jobs` is out of range (1..64)
UNKNOWN_OPTION: unknown option `--chek`
  maybe --check
CONFLICT: `--check` cannot be used with `--write`
MISSING_REQUIRED: the argument `<PATHS>` is required
["a.txt", "-x"] false jobs=4 (false) verbose=0 AUTO

Does things to files.

Usage: tool [OPTIONS] <PATHS>...

Arguments:
  <PATHS>...          Files to process

Options:
  -c, --[no-]check    Only report
      --[no-]write    Rewrite the files
  -j, --jobs <JOBS>   Parallel jobs [default: 4] [range: 1..64] [env: TOOL_JOBS]
  -v, --verbose       Say more (repeat for more)
      --color <WHEN>  When to colour [possible values: auto, always, never]
  -h, --help          Print help
  -V, --version       Print version
```

The second result says which fields the user supplied, on the command line or through the environment, so you can tell a default from a value that happens to equal it. An `Error` carries a `kind`, a `message` ready to show, the `usage` line, and in `suggestion` the nearest valid name when somebody mistypes one. `parse` exits with status 2 on a bad command line, and with 0 after `--help` or `--version`, the latter existing only when `HELP` has a `version`.

## Fields and notes

A field takes one `@Arg(...)` note, read by [`Reflect`](reflect.md): `@Arg(short="c", env="JOBS", range(1, 64))`. The table shows each argument on its own.

The type of a field decides what it accepts: `bool` is a flag (with a `--no-` form), integers and floats are checked against the range of their type, so a `u8` rejects 256, strings are taken as they are, an enum offers its values in lowercase, and `[..] T` collects a repeated option. The option's name is the field's, with `-` for `_`.

| Note | Effect |
| --- | --- |
| `@Arg(positional)` | taken by position instead of by name; only the last one may be an array |
| `@Arg(short="c", long="name")` | a one-letter name, and another long name |
| `@Arg(env="NAME")` | read from the environment when not given |
| `@Arg(range(1, 64))` | limits on a number |
| `@Arg(value="FILE")` | the name shown in help |
| `@Arg(count)` | counts repetitions, as in `-vvv` |
| `@Arg(required)` | must be given |
| `@Arg(conflicts("other"), requires("other"))` | relations between options |
| `@Arg(hidden)` | left out of help |
| `@Arg(global)` | also accepted after a subcommand |

`HELP` holds `about`, `version` and one string per field. Leaving a field without help is a warning, and an unknown note, a duplicate name or an unsupported type is an error that names the field.

## Subcommands

An enum field marked `@Arg(subcommand)` says which command was chosen, and each of its values selects the struct field of the same name, also marked `@Arg(subcommand)`, so `REMOTE_ADD` picks `remote_add` and is typed `remote-add`. Each of those structs has a help block of its own inside the parent's. A command that has subcommands can't take positionals, and one is required unless the enum field is also marked `@Arg(optional)`.

```jai no_run
#import "Basic";
Args :: #import "Extensions/Args";

Add :: struct {
    name: string; @Arg(positional, required)
    url:  string; @Arg(positional, required)
}
Remove :: struct {
    name: string; @Arg(positional, required)
}
Command :: enum { REMOTE_ADD; REMOTE_REMOVE; }

Cli :: struct {
    verbose: bool; @Arg(short="v", global)
    command: Command; @Arg(subcommand)
    remote_add: Add; @Arg(subcommand)
    remote_remove: Remove; @Arg(subcommand)
}

HELP :: Args.Help(Cli).{
    about = "Manage remotes.",
    verbose = "Say more",
    remote_add = .{ about = "Add a remote", name = "Its name", url = "Where it is" },
    remote_remove = .{ about = "Drop a remote", name = "Its name" },
};

main :: () {
    cli := Args.parse(Cli, HELP);
    if cli.command == {
        case .REMOTE_ADD; print("add % % (%)\n", cli.remote_add.name, cli.remote_add.url, cli.verbose);
        case .REMOTE_REMOVE; print("remove %\n", cli.remote_remove.name);
    }
}
```

```sh
$ remotes remote-add origin https://x.example -v
add origin https://x.example (true)
```

## Help, colour and completions

`help_text(T, HELP)` returns what `--help` prints, and `completions(T, HELP, shell)` returns a script for `.BASH`, `.ZSH`, `.FISH` or `.POWERSHELL`, to be saved where that shell loads completions from. Colour in help and errors follows `NO_COLOR`, `FORCE_COLOR`, `CLICOLOR_FORCE` and `TERM=dumb`, and is otherwise on when the stream is a terminal, which `set_color_mode` overrides.

## Compared with `Command_Line`

The standard library's `Command_Line` also fills a struct from the arguments, and tells you only whether that worked.

| Feature | Command_Line | Extensions/Args |
| --- | --- | --- |
| Failure | `success = false`; nothing says why | an `Error` with a kind, a message, the usage and the nearest known name |
| Option names | the field name | the field name, plus `short` and `env` |
| Value checks | the field type | the field type, `range` and `required` |
| Relations between options | none | `conflicts` and `requires` |
| Subcommands | no | `subcommand` |
| Help, version and shell completions | a list of the options | `--help`, `--version` and completions for several shells |

## Generated code

`parse` is an `#insert` of text that `generate.jai` writes at compile time from `type_info`, one small procedure per option, so nothing reflects while the program parses. `runtime.jai` holds the loop over the tokens that calls them, and help and completions are rendered from a `Command_Spec` tree that a second generated procedure builds.
