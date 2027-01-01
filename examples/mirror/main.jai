// mirror: keeps two folders the same, on one machine or across the network. README.md is the guide.
//
//     jaic examples/mirror/main.jai -exe mirror
//     ./mirror sync photos backup
//     ./mirror watch photos backup
//     ./mirror serve backup --address 127.0.0.1:7879 &
//     ./mirror remote photos --address 127.0.0.1:7879

#import "Basic";
Args :: #import "Extensions/Args";
F :: #import "Extensions/File";
Io :: #import "Extensions/Io";
#import,dir "sync";

Command :: enum {
    SYNC;
    WATCH;
    SERVE;
    REMOTE;
}

Cli :: struct {
    command: Command; @Arg(positional, required)
    first: string; @Arg(positional, required)
    second: string; @Arg(positional)
    address: string = "127.0.0.1:7879"; @Arg(short="a")
    dry_run: bool; @Arg(short="n")
    rounds: int; @Arg(short="r")
}

CLI_HELP :: Args.Help(Cli).{
    about = "Keep two folders the same, here or across a network.",
    command = "sync, watch, serve or remote",
    first = "The folder (for serve and remote, the one here)",
    second = "sync and watch: the other folder",
    address = "serve: where to listen; remote: the server",
    dry_run = "Only say what would happen",
    rounds = "watch: stop after this many synchronisations that changed something",
};

report :: (result: Result) {
    print("% copied, % deleted, % conflicts, % failed\n", result.copied, result.deleted, result.conflicts, result.failed);
}

run_remote :: (cli: *Cli) -> bool {
    stream, error := Io.connect(cli.address);
    if error != .NONE {
        log_error("Cannot connect to %: %", cli.address, error);
        return false;
    }

    defer Io.close(stream);
    here := folder_peer(cli.first);
    there := remote_peer(stream, cli.address);
    // Outlives the temporary storage that watching resets.
    state_file := copy_string(F.join(cli.first, STATE_NAME));
    result, ok := synchronise(*here, *there, state_file, cli.dry_run);

    report(result);

    return ok;
}

run :: (cli: *Cli) -> bool {
    if #complete cli.command == {
        case .SYNC; #through;
        case .WATCH;
            if !cli.second {
                log_error("% needs two folders", cli.command);
                return false;
            }

            a := folder_peer(cli.first);
            b := folder_peer(cli.second);
            // Outlives the temporary storage that watching resets.
            state_file := copy_string(F.join(cli.first, STATE_NAME));

            if cli.command == .WATCH return watch_folders(*a, *b, state_file, cli.rounds);

            result, ok := synchronise(*a, *b, state_file, cli.dry_run);

            report(result);

            return ok;
        case .SERVE;
        case .REMOTE;
    }

    Run :: struct {
        cli: *Cli;
        ok: bool;
    }

    r := Run.{ cli, false };

    Io.io_run((r: *Run) {
        if r.cli.command == .SERVE r.ok = serve(r.cli.first, r.cli.address);
        else r.ok = run_remote(r.cli);
    }, *r);

    return r.ok;
}

main :: () {
    cli := Args.parse(Cli, CLI_HELP);
    if !run(*cli) exit(1);
}
