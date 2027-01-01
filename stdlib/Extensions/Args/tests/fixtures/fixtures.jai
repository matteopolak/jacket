// Declarations shared by the Args tests (loaded by them; not a test itself).

Args :: #import "Extensions/Args";

Color :: enum {
    AUTO;
    ALWAYS;
    NEVER;
}

// The shape from the design: positionals, flags, a bounded option read from the environment,
// an enum, a metavar and a counter.
Cli :: struct {
    paths: [..] string; @Arg(positional)
    check: bool; @Arg(short="c")
    jobs: int = 4; @Arg(short="j", env="JAIFMT_JOBS", range(1, 64))
    color: Color = .AUTO;
    config: string; @Arg(value="FILE")
    verbose: u8; @Arg(short="v", count)
}

HELP :: Args.Help(Cli).{
    about = "Format Jai source files.",
    version = "1.2.3",
    paths = "Files or directories to format",
    check = "Do not write; list the files that would change",
    jobs = "Parallel jobs",
    color = "When to colour the output",
    config = "Use this config file",
    verbose = "Say more (repeat for more)",
};

// Every field type once, with defaults, ranges and repeatable options.
Kinds :: struct {
    flag: bool;
    on_by_default: bool = true;
    small: u8;
    wide: s64;
    signed: s16 = -5;
    ratio: float64 = 0.5;
    single: float;
    name: string;
    color: Color;
    fallback: Color = .NEVER;
    ids: [..] int; @Arg(short="i")
    tags: [..] string;
    shades: [..] Color;
    tolerance: float; @Arg(range(0.0, 1.5))
    level: int; @Arg(range(-3, 3), long="lvl")
    output_dir: string; @Arg(short="o")
    secret: string; @Arg(hidden)
}

KINDS_HELP :: Args.Help(Kinds).{
    flag = "A flag",
    on_by_default = "A flag that starts on",
    small = "A u8",
    wide = "An s64",
    signed = "An s16",
    ratio = "A float64",
    single = "A float",
    name = "A string",
    color = "An enum",
    fallback = "An enum with a non-zero default",
    ids = "Repeat for many ids",
    tags = "Repeat for many tags",
    shades = "Repeat for many colours",
    tolerance = "Bounded float",
    level = "Bounded int",
    output_dir = "Where to write",
};

// Relations between options.
Relations :: struct {
    input: string; @Arg(short="i", conflicts("stdin"))
    stdin: bool; @Arg(conflicts("input"), requires("format"))
    format: string;
    mode: string; @Arg(required)
    paths: [..] string; @Arg(positional)
}

RELATIONS_HELP :: Args.Help(Relations).{ input = "Input file", stdin = "Read standard input", format = "Format", mode = "Mode", paths = "More files" };

// Two required positionals and a trailing list.
Copy :: struct {
    source: string; @Arg(positional, required)
    target: string; @Arg(positional, required, value="DEST")
    extra: [..] string; @Arg(positional)
    force: bool; @Arg(short="f")
}

COPY_HELP :: Args.Help(Copy).{ source = "What to copy", target = "Where to put it", extra = "Also copy these", force = "Overwrite" };

// Subcommands, with a global option and a nested level.
Command :: enum {
    BUILD;
    RUN;
    REMOTE_ADD;
}

Build_Args :: struct {
    release: bool; @Arg(short="r")
    target: string; @Arg(env="BUILD_TARGET")
    files: [..] string; @Arg(positional)
}

Run_Args :: struct {
    program: string; @Arg(positional, required)
    arguments: [..] string; @Arg(positional)
}

Remote_Add_Args :: struct {
    name: string; @Arg(positional, required)
    url: string; @Arg(positional, required)
}

Tool :: struct {
    verbose: u8; @Arg(short="v", count, global)
    config: string; @Arg(value="FILE", global)
    quiet: bool; @Arg(short="q", conflicts("verbose"))
    command: Command; @Arg(subcommand)
    build: Build_Args; @Arg(subcommand)
    run: Run_Args; @Arg(subcommand)
    remote_add: Remote_Add_Args; @Arg(subcommand)
}

TOOL_HELP :: Args.Help(Tool).{
    about = "A build tool.",
    version = "0.1.0",
    verbose = "More output (repeat for more)",
    config = "Configuration file",
    quiet = "Less output",
    build = .{ about = "Compile the project", release = "Optimise", target = "Target triple", files = "Files to build" },
    run = .{ about = "Run a program", program = "Program to run", arguments = "Arguments for the program" },
    remote_add = .{ about = "Add a remote", name = "Remote name", url = "Remote URL" },
};

// A selector that may be left out.
Maybe_Command :: enum {
    INIT;
    CLEAN;
}

Init_Args :: struct {
    path: string; @Arg(positional)
}

Clean_Args :: struct {
    all: bool;
}

Optional_Tool :: struct {
    dry_run: bool; @Arg(short="n")
    command: Maybe_Command; @Arg(subcommand, optional)
    init: Init_Args; @Arg(subcommand)
    clean: Clean_Args; @Arg(subcommand)
}

OPTIONAL_HELP :: Args.Help(Optional_Tool).{
    dry_run = "Do nothing",
    init = .{ path = "Where" },
    clean = .{ all = "Everything" },
};
