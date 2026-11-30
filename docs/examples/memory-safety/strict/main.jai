#import "Basic";

show :: (verbose: bool) {
    names: [..] string;

    array_add(*names, "ada");
    first := *names[0];

    if verbose array_add(*names, "grace");

    print("%\n", first.*);
}
