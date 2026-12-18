// test: compile_fail("a list of a bool")
#import "Basic";
Args :: #import "Extensions/Args";

Cli :: struct {
    value: [..] bool;
}

HELP :: Args.Help(Cli).{ about = "Checks a field type." };

main :: () {
    cli, set := Args.parse(Cli, HELP);
    print("%\n", cli.value);
}
