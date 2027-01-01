// inventory: a gRPC service and its client. README.md is the guide.
//
//     jaic examples/inventory/main.jai -exe inventory
//     cd examples/inventory
//     ../../inventory serve &
//     ../../inventory put apple 5 0.5
//     ../../inventory get apple

#import "Basic";
Args :: #import "Extensions/Args";
Io :: #import "Extensions/Io";
#import,dir "service";

Command :: enum {
    SERVE;
    PUT;
    GET;
    WATCH;
    IMPORT;
    ADJUST;
    LOAD;
}

Cli :: struct {
    command: Command; @Arg(positional, required)
    sku: string; @Arg(positional)
    quantity: s32; @Arg(positional)
    price: float64 = 1; @Arg(positional)
    deltas: [..] s32; @Arg(long="delta", short="d")
    address: string = "127.0.0.1:7880"; @Arg(short="a")
    cert: string = "certs/cert.pem";
    key: string = "certs/key.pem";
    count: s32 = 100; @Arg(short="n")
}

CLI_HELP :: Args.Help(Cli).{
    about = "An inventory service over gRPC.",
    command = "serve, put, get, watch, import, adjust or load",
    sku = "Item, or prefix for watch",
    quantity = "put: how many",
    price = "put: unit price",
    address = "Server address",
    cert = "Certificate the client trusts, and the server shows",
    key = "The server's private key",
    deltas = "adjust: a change to apply, repeatable",
    count = "import/load/watch: how many",
};

run_command_line :: (cli: *Cli) -> bool {
    client: Client;
    if !open_client(*client, tprint("https://%", cli.address), cli.cert) return false;

    defer close_client(*client);

    if #complete cli.command == {
        case .PUT; return do_put(*client, cli.sku, cli.quantity, cli.price);
        case .GET; return do_get(*client, cli.sku);
        case .WATCH; return do_watch(*client, cli.sku, cli.count);
        case .IMPORT; return do_import(*client, cli.count);
        case .ADJUST; return do_adjust(*client, cli.sku, cli.deltas);
        case .LOAD; return do_load(*client, cli.count);
        case .SERVE; return false;
    }
}

main :: () {
    cli := Args.parse(Cli, CLI_HELP);

    // `serve` runs its own schedulers; the client needs one.
    if cli.command == .SERVE {
        if !serve(cli.address, cli.cert, cli.key) exit(1);
        return;
    }

    Run :: struct {
        cli: *Cli;
        ok: bool;
    }

    run := Run.{ cli = *cli };

    Io.io_run((run: *Run) {
        run.ok = run_command_line(run.cli);
    }, *run);
    if !run.ok exit(1);
}
