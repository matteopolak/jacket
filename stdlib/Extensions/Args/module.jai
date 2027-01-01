// Command-line parsing from a struct: each field is an option, notes like `@Arg(short="c")` refine it.
// [parse] handles `--help`, `--version` and bad input for you; [try_parse] returns the error
// instead, which suits tests. [help_text] and [completions] render the same description.
//
// ```jai
// Args :: #import "Extensions/Args";
//
// Cli :: struct {
//     paths: [..] string; @Arg(positional)
//     check: bool; @Arg(short="c")
//     jobs: int = 4; @Arg(short="j", env="TOOL_JOBS", range(1, 64))
// }
//
// HELP :: Args.Help(Cli).{ about = "Does things.", paths = "Files to read", check = "Only check", jobs = "Parallel jobs" };
//
// main :: () {
//     cli, set := Args.parse(Cli, HELP); // --help, --version, errors (exit 2) are handled
//     if set.jobs print("jobs: %\n", cli.jobs); // set.<field> is true when the user supplied it
// }
// ```
//
// The parser is generated from the struct at compile time, so parsing is plain string
// comparisons and stores into the fields.

// Why parsing stopped. HELP and VERSION are not failures: `error.text` is what to print.
Error_Kind :: enum u8 {
    NONE;
    HELP;
    VERSION;
    UNKNOWN_OPTION;
    UNKNOWN_COMMAND;
    MISSING_VALUE;
    INVALID_VALUE;
    OUT_OF_RANGE;
    UNEXPECTED_VALUE;
    UNEXPECTED_ARGUMENT;
    MISSING_REQUIRED;
    MISSING_COMMAND;
    CONFLICT;
    REQUIRES;
}

// What went wrong (or what to print for `--help`), with enough detail to build your own message.
// `message` is ready to show; `suggestion` is the closest known name when the user mistyped one.
Error :: struct {
    kind: Error_Kind;
    message: string; // `unknown option `--chek``
    option: string; // the option or argument the message is about, as written (`--chek`)
    value: string; // the offending value, when there is one
    suggestion: string; // the nearest known name (`--check`), when one is close
    command: string; // the command that failed, `tool build`
    usage: string; // `tool build [OPTIONS] <PATH>`
    text: string; // for .HELP and .VERSION: what to print
}

// Which output gets colour in help and errors. `AUTO` follows NO_COLOR, FORCE_COLOR,
// CLICOLOR_FORCE, TERM and whether the stream is a terminal.
Color_Mode :: enum u8 {
    AUTO;
    ALWAYS;
    NEVER;
}

// Whether help and error output use color.
color_mode := Color_Mode.AUTO;

// Sets the colour mode for help and error output from now on.
//
// ```jai
// Args :: #import "Extensions/Args";
//
// Args.set_color_mode(.NEVER);
// assert(!Args.color_enabled(.OUTPUT));
// ```
//
// - mode: the mode to use.
set_color_mode :: (mode: Color_Mode) {
    color_mode = mode;
}

// The shells [completions] can write a script for.
Shell :: enum u8 {
    BASH;
    ZSH;
    FISH;
    POWERSHELL;
}

// The help strings for `T`: `about` and `version`, then one string per option, named after the
// field.
// A subcommand's field holds that subcommand's own Help. A field not named in the literal has
// no help; that is a compile-time warning unless the field is `@Arg(hidden)`.
Help :: struct(T: Type) {
    about: string;
    version: string;
    #insert -> string {
        return help_members(T);
    };
}

// One bool per field of `T`: true when the user supplied the option (on the command line or
// through its `@env`). A subcommand field holds the Is_Set of that subcommand's struct.
Is_Set :: struct(T: Type) {
    #insert -> string {
        return set_members(T);
    };
}

// Parses `argv` (element 0 is the program name) into a `T`. Never prints and never exits.
// `error.kind` is .NONE on success; .HELP and .VERSION carry the text to print in `error.text`.
// On any error the returned struct holds what was parsed so far. `environment` holds
// "NAME=value" entries that win over the process environment when an `@env` option is looked
// up (for tests; leave it empty to read the real one).
//
// ```jai
// Args :: #import "Extensions/Args";
//
// Cli :: struct {
//     paths: [..] string; @Arg(positional)
//     check: bool; @Arg(short="c")
//     jobs: int = 4; @Arg(short="j", env="TOOL_JOBS", range(1, 64))
// }
//
// HELP :: Args.Help(Cli).{ about = "Does things.", paths = "Files to read", check = "Only check", jobs = "Parallel jobs" };
//
// main :: () {
//     cli, error, set := Args.try_parse(Cli, HELP, .["tool", "-c", "--jobs=8", "a.jai", "b.jai"]);
//     assert(error.kind == .NONE);
//     assert(cli.check && cli.jobs == 8 && cli.paths.count == 2 && cli.paths[1] == "b.jai");
//     assert(set.jobs && set.check && set.paths);
//
//     // The environment argument stands in for the process's own, and the option given on the line wins.
//     cli, error, set = Args.try_parse(Cli, HELP, .["tool"], .["TOOL_JOBS=16"]);
//     assert(error.kind == .NONE && cli.jobs == 16 && set.jobs);
//
//     // A failure is returned, never printed: the kind says what went wrong, the message says it in words.
//     cli, error, set = Args.try_parse(Cli, HELP, .["tool", "--jobs", "100"]);
//     assert(error.kind != .NONE && error.message.count > 0);
//     cli, error, set = Args.try_parse(Cli, HELP, .["tool", "--help"]);
//     assert(error.kind == .HELP && error.text.count > 0);
// }
// ```
//
// - $T: the struct whose fields are the options.
// - $help: the help strings for `T`.
// - argv: the arguments, program name first.
// - environment: "NAME=value" entries that override the process environment for `@env` lookups.
try_parse :: ($T: Type, $help: Help(T), argv: [] string, environment: [] string = .[]) -> T, Error, Is_Set(T) {
    out: T;
    set: Is_Set(T);
    state: Parse_State;
    state.argv = argv;
    state.cursor = 1;
    state.environment = environment;
    state.program = program_name(argv);

    describe_root :: (program: string) -> Command_Spec {
        return describe(T, help, program);
    }

    state.describe = describe_root;
    ok := parse_command(T, help, *state, *out, *set);
    if !ok finish_error(*state);

    return out, state.error, set;
}

// Parses the process's arguments. `--help` and `--version` print and exit 0; a bad command
// line prints the error with a usage hint to stderr and exits 2.
//
// ```jai,no_run
// Args :: #import "Extensions/Args";
//
// Cli :: struct {
//     name: string = "world"; @Arg(short="n")
// }
// HELP :: Args.Help(Cli).{ about = "Greets.", name = "Who to greet" };
//
// cli, set := Args.parse(Cli, HELP);
// print("hello, %\n", cli.name);
// ```
//
// - $T: the struct whose fields are the options.
// - $help: the help strings for `T`.
parse :: ($T: Type, $help: Help(T)) -> T, Is_Set(T) {
    argv := get_command_line_arguments();
    out, error, set := try_parse(T, help, argv);

    if error.kind == .HELP || error.kind == .VERSION {
        write_output(error.text);
        terminate_process(0);
    }

    if error.kind != .NONE {
        report(error);
        terminate_process(2);
    }

    return out, set;
}

// Writes `text` to standard output. `print` does not say when its write fails; this ends the program with
// status 2 and the reason, so that a full disk is not taken for success. A reader that has gone (`| head`) is
// not a failure. In WebAssembly it is `print`.
//
// ```jai
// Args :: #import "Extensions/Args";
//
// Args.write_output("done\n");
// ```
write_output :: (text: string) {
    written, reason := write_standard_output(text);

    if written return;

    report_output_failure(reason);
    terminate_process(2);
}

// The completion script for `shell`, to be saved where that shell loads completions from. The
// program name is argv[0]'s basename unless `program` says otherwise.
//
// ```jai
// Args :: #import "Extensions/Args";
//
// Cli :: struct {
//     verbose: bool; @Arg(short="v")
// }
// HELP :: Args.Help(Cli).{ verbose = "Talk more" };
//
// script := Args.completions(Cli, HELP, .BASH, "tool");
// assert(script.count > 0);
// ```
//
// - $T: the struct whose fields are the options.
// - $help: the help strings for `T`.
// - shell: the shell to write the script for.
// - program: the command name to complete; "" uses argv[0]'s basename.
completions :: ($T: Type, $help: Help(T), shell: Shell, program := "") -> string {
    spec := describe(T, help, ifx program.count then program else program_name(get_command_line_arguments()));
    return completion_script(*spec, shell);
}

// The help text of the whole program (what `--help` prints), for tools that show it themselves.
//
// ```jai
// Args :: #import "Extensions/Args";
//
// Cli :: struct {
//     verbose: bool; @Arg(short="v")
// }
// HELP :: Args.Help(Cli).{ about = "Does things.", verbose = "Talk more" };
//
// text := Args.help_text(Cli, HELP, "tool");
// assert(text.count > 0);
// ```
//
// - $T: the struct whose fields are the options.
// - $help: the help strings for `T`.
// - program: the name shown in the usage line; "" uses argv[0]'s basename.
// - color: whether to include ANSI colour codes.
help_text :: ($T: Type, $help: Help(T), program := "", color := false) -> string {
    spec := describe(T, help, ifx program.count then program else program_name(get_command_line_arguments()));
    return render_help(*spec, .[], color);
}

#scope_module

#import "Basic";
#import "String";
#import "Compiler";
Reflect :: #import "Extensions/Reflect";

#load "runtime.jai";
#load "render.jai";
#load "platform.jai";
#load "generate.jai";
#load "../../internal/derive-notes/notes.jai";
#load "completions.jai";

// The generated parser for `T`; recursive for subcommands.
parse_command :: ($T: Type, $help: Help(T), state: *Parse_State, out: *T, set: *Is_Set(T)) -> bool {
    #insert -> string {
        analysis := analyze(T, help.version.count > 0, false);
        if !analysis.ok return "return false;";
        return tprint("%\n%", generate_help_checks(*analysis), generate_command(*analysis, help.version.count > 0));
    };
}

describe :: ($T: Type, $help: Help(T), program: string) -> Command_Spec {
    spec: Command_Spec;
    spec.name = program;
    spec.about = help.about;
    spec.version = help.version;
    defaults: T;

    #insert -> string {
        analysis := analyze(T, help.version.count > 0, true);
        if !analysis.ok return "";
        return generate_description(*analysis);
    };

    return spec;
}

program_name :: (argv: [] string) -> string {
    if !argv.count return "program";

    name := path_filename(argv[0]);

    if ends_with(name, ".exe") name = slice(name, 0, name.count - 4);

    return ifx name.count then name else "program";
}

// Fills in the rest of a failed parse: the help or version text, the usage line, the
// suggestion for a mistyped name.
finish_error :: (state: *Parse_State) {
    error := *state.error;
    root := state.describe(state.program);
    active := find_command(*root, state.path);

    names: [..] string;

    array_add(*names, state.program);
    for state.path array_add(*names, it);

    error.command = join(..names, " ");

    if error.kind == .HELP {
        error.text = render_help(*root, state.path, color_enabled(.OUTPUT));
        return;
    }

    if error.kind == .VERSION {
        error.text = sprint("% %\n", root.name, root.version);
        return;
    }

    error.usage = copy_string(usage_line(*root, state.path));

    if error.kind == .UNKNOWN_OPTION {
        long: [..] string;

        for active.options if !it.hidden {
            array_add(*long, tprint("--%", it.long));
            if it.negatable array_add(*long, tprint("--no-%", it.long));
        }

        array_add(*long, "--help");
        if root.version.count array_add(*long, "--version");
        if begins_with(error.option, "--") error.suggestion = copy_string(closest(error.option, long));
    } else if error.kind == .UNKNOWN_COMMAND {
        commands: [..] string;
        for active.subcommands array_add(*commands, it.name);
        error.suggestion = copy_string(closest(error.value, commands));
    }
}
