// test: compile_fail("a list of the struct `Inner`")
#import "Basic";
Args :: #import "Extensions/Args";

Inner :: struct {
    a: s64;
}

Cli :: struct {
    value: [..] Inner;
}

HELP :: Args.Help(Cli).{ about = "Checks a field type." };

main :: () {
    cli, set := Args.parse(Cli, HELP);
    print("%\n", cli.value);
}
