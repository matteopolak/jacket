// Ours: that a `#run` gives what the same procedure gives when the program runs it.
#import "Basic";

past_the_end :: () -> int {
    x := 42;
    p := *x + 1;

    p -= 1;

    return p.*;
}

Name :: #type,distinct string;

Named :: struct {
    name: Name;
}

named :: () -> Named {
    return .{ xx copy_string("hello") };
}

bare_name :: () -> Name {
    return xx copy_string("bare");
}

main :: () {
    held :: #run named();
    bare :: #run bare_name();

    assert((cast(string) held.name) == "hello");
    assert((cast(string) bare) == "bare");

    constant :: #run past_the_end();

    assert(constant == 42);
    assert(past_the_end() == 42);
}
