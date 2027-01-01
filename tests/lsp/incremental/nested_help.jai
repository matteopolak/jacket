// `Help(Cli)` holds a `Help(Serve)`, which nothing else asks for. Used by
// `crates/jai-language-server/tests/incremental_fresh.rs`.
Args :: #import "Extensions/Args";

Serve :: struct {
    port: int = 25; @Arg(range(1, 65535))
}

Client :: struct {
    name: string;
}

Command :: enum {
    SERVE;
    CLIENT;
}

Cli :: struct {
    command: Command; @Arg(subcommand)
    serve: Serve; @Arg(subcommand)
    client: Client; @Arg(subcommand)
}

HELP :: Args.Help(Cli).{ serve = .{ port = "Port" }, client = .{ name = "Name" } };

main :: () {}
