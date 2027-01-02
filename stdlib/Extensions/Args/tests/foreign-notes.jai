// Another module's notes beside `@Arg`, some named like its arguments: Args leaves them alone.
#import "Basic";
Args :: #import "Extensions/Args";

Cli :: struct {
    jobs: int = 4; @Range(1, 2) @Arg(short="j") @Value
    name: string; @Value(x) @Short=n @Env @Count(3) @range @short(n) @hidden=yes
}

HELP :: Args.Help(Cli).{ jobs = "Parallel jobs", name = "A label" };

main :: () {
    cli, error := Args.try_parse(Cli, HELP, .["tool", "-j", "8", "--name=a"]);

    assert(error.kind == .NONE, "%", error.message);
    assert(cli.jobs == 8 && cli.name == "a");
}

//= exit 0
