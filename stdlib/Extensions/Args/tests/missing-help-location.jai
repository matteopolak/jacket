// test: warns("missing-help-location.jai:5:8")
#import "Basic";
Args :: #import "Extensions/Args";

Cli :: struct { // jailint: allow(metaprogram-warning) the warning is what is tested
    value := 4;
}

HELP :: Args.Help(Cli).{ about = "Checks where a missing help text is reported." };

main :: () {
    cli := Args.parse(Cli, HELP);
    print("%\n", cli.value);
}

// Ours: the warning points at the program's struct, not into the library
//= stdout
//| 4
