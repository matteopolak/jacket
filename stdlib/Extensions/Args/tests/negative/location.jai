// test: compile_fail("location.jai:5:8")
#import "Basic";
Args :: #import "Extensions/Args";

Cli :: struct {
    value := 4; @Arg(bogus)
}

HELP :: Args.Help(Cli).{ about = "Checks where a bad note is reported." };

main :: () {
    cli := Args.parse(Cli, HELP);
    print("%\n", cli.value);
}

// Ours: a complaint about a field points at its struct, not into the library
