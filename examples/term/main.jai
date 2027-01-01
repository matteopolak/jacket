// A small VT terminal; see README.md for flags, keys and supported sequences.
#import "Basic";
#import "Extensions/System";
#import "String";
#import "Extensions/UI";
#import "Extensions/Font";
Color_Space :: #import "Extensions/Color";
Args :: #import "Extensions/Args";
#load "terminal.jai";
#load "smoke.jai";

Cli :: struct {
    command: string; @Arg(short="c")
    smoke: bool;
    frame: string;
}

HELP :: Args.Help(Cli).{
    about = "A small terminal on Extensions/UI, with a real macOS/Linux PTY.",
    command = "Run a command through /bin/sh instead of $SHELL",
    smoke = "Run headless PTY and display-list checks",
    frame = "Write an offscreen PNG during --smoke (requires GPU)",
};

main :: () {
    cli, _ := Args.parse(Cli, HELP);
    if cli.smoke {
        smoke(cli.frame);
        return;
    }

    #if OS != .MACOS && OS != .LINUX && OS != .WINDOWS {
        print("term: pseudoterminals are supported on macOS, Linux and Windows\n");
        exit(2);
    }

    #if OS == .WINDOWS {
        shell := environment_variable("COMSPEC");
        if shell.count == 0 shell = "cmd.exe";
    } else {
        shell := environment_variable("SHELL");
        if shell.count == 0 shell = "/bin/sh";
        if cli.command.count > 0 shell = "/bin/sh";
    }

    app: App;

    if !Term.start_session(*app.session, shell, cli.command) {
        print("term: cannot open PTY\n");
        exit(1);
    }

    defer Term.close_session(*app.session);
    if !run_app(.{ title = "Jacket terminal", width = 820, height = 540 }, *app, build_terminal) exit(1);
}
