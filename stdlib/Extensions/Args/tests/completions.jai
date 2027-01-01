// test: skip_on(.WASM, reason = "needs the Process module, which has no wasm target")
// Args completion scripts for each shell against golden texts (data/golden.jai), plus checks
// that the scripts name what the declarations declare.
//
//     jaic stdlib/Extensions/Args/tests/completions.jai -interp
//
// After an intended change, regenerate the goldens with data/bless.jai.

#import "Basic";
#import "String";
P :: #import "Process";

#load "fixtures/outputs.jai";
#load "fixtures/golden.jai";

failures := 0;

fail :: (format: string, args: ..Any) {
    print("FAIL: ");
    print(format, ..args);
    print("\n");
    failures += 1;
}

expect :: (condition: bool, what: string) {
    if !condition fail("%", what);
}

golden :: (name: string) -> string {
    if name == {
        case "CLI_BASH"; return CLI_BASH;
        case "CLI_ZSH"; return CLI_ZSH;
        case "CLI_FISH"; return CLI_FISH;
        case "CLI_POWERSHELL"; return CLI_POWERSHELL;
        case "TOOL_BASH"; return TOOL_BASH;
        case "TOOL_ZSH"; return TOOL_ZSH;
        case "TOOL_FISH"; return TOOL_FISH;
        case "TOOL_POWERSHELL"; return TOOL_POWERSHELL;
    }

    return "";
}

// What the bash script offers for the command line `words`, the last one being completed.
// The words are split as bash splits them, with `=` on its own.
bash_offers :: (script: string, function: string, words: string) -> string {
    program := tprint("%\nCOMP_WORDS=(%)\nCOMP_CWORD=$((${#COMP_WORDS[@]}-1))\n%\necho \"${COMPREPLY[*]}\"\n", script, words, function);
    result, output := P.run_command("bash", "-c", program, capture_and_return_output = true);
    expect(result.type == .EXITED && result.exit_code == 0, tprint("bash runs the script for %", words));

    return trim(output);
}

// Runs the scripts in bash, where there is one.
test_bash :: () {
    #if OS != .WINDOWS {
        script := Args.completions(Tool, TOOL_HELP, .BASH, "tool");
        offers := bash_offers(script, "_tool", "tool --config build ''");

        expect(offers == "build run remote-add", tprint("an option value is not taken for a subcommand: %", offers));
        offers = bash_offers(script, "_tool", "tool --config = run ''");
        expect(offers == "build run remote-add", tprint("nor is one after `=`: %", offers));
        offers = bash_offers(script, "_tool", "tool --config build bu");
        expect(offers == "build", tprint("a subcommand after an option value: %", offers));

        script = Args.completions(Cli, HELP, .BASH, "jaifmt");
        offers = bash_offers(script, "_jaifmt", "jaifmt --color = al");
        expect(offers == "always", tprint("--color=al completes the value: %", offers));
        offers = bash_offers(script, "_jaifmt", "jaifmt --color =");
        expect(offers == "auto always never", tprint("--color= offers every value: %", offers));
    }
}

first_difference :: (a: string, b: string) -> s64 {
    for 0..min(a.count, b.count) - 1 if a[it] != b[it] return it;
    return min(a.count, b.count);
}

Clock :: struct {
    start: string; @Arg(value="HH:MM")
    größe: string;
    name: string;
}

CLOCK_HELP :: Args.Help(Clock).{ about = "Sets a clock." };

main :: () {
    // In zsh a `:` ends a value's name, so one inside the name is escaped.
    clock := Args.completions(Clock, CLOCK_HELP, .ZSH, "clock");

    expect(contains(clock, "[]:HH\\:MM: '"), tprint("a value named HH:MM keeps its name: %", clock));

    for completion_outputs() {
        expected := golden(it.name);
        if it.text != expected {
            fail("% differs from its golden text; first difference at byte %\n--- actual ---\n%\n--- expected ---\n%", it.name, first_difference(it.text, expected), it.text, expected);
        }
    }

    // Every option and subcommand the declarations make appears in every script.
    shells := Args.Shell.[.BASH, .ZSH, .FISH, .POWERSHELL];
    for shell: shells {
        script := Args.completions(Tool, TOOL_HELP, shell, "tool");

        for string.["verbose", "config", "quiet", "release", "target", "build", "run", "remote-add"] {
            expect(contains(script, it), tprint("% completions mention %", shell, it));
        }

        expect(!contains(script, "secret"), "no hidden options");
        script = Args.completions(Cli, HELP, shell, "jaifmt");

        for string.["check", "jobs", "color", "config", "verbose", "always", "never", "auto"] {
            expect(contains(script, it), tprint("% completions mention %", shell, it));
        }
    }

    // A hidden option is left out.
    script := Args.completions(Kinds, KINDS_HELP, .FISH, "kinds");

    expect(!contains(script, "secret") && contains(script, "-l lvl") && contains(script, "-l output-dir"), "hidden options are not completed; renamed ones use their new name");

    test_bash();

    if failures {
        print("% failures\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= exit 0
