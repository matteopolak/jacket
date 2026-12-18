// test: compile_fail("a list of an array")
#import "Basic";
Args :: #import "Extensions/Args";

Cli :: struct {
    value: [..][2] s64;
}

HELP :: Args.Help(Cli).{ about = "Checks a field type." };

main :: () {
    cli, set := Args.parse(Cli, HELP);
    print("%\n", cli.value);
}
