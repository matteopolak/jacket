// Ours: an argument such as -5 is a value, since no option's name starts with a digit.
#import "Basic";
#import "Command_Line";

Options :: struct {
    count: s32;
    verbose: bool;
}

main :: () {
    ok, options, _, free := parse_arguments(Options, args = string.["-5", "-.25", "-count", "-3", "-0x1f", "-verbose"]);

    assert(ok && options.count == -3 && options.verbose);
    assert(free.count == 3 && free[0] == "-5" && free[1] == "-.25" && free[2] == "-0x1f");

    // Without free arguments it is refused like any other one.
    ok = parse_arguments(Options, 0, args = string.["-5"]);
    assert(!ok);

    // A dash before anything else still names an option.
    ok = parse_arguments(Options, args = string.["-x5"]);
    assert(!ok);
    ok = parse_arguments(Options, args = string.["-."]);
    assert(!ok);
    print("ok\n");
}

//= stdout
//| ok
