// test: should_fail("cannot format an Any without payload storage")
// Prints 7 and true, then faults when it prints the null dereference; nothing after it runs.
#import "Basic";

main :: () {
    value := 7;
    pointer := *value;

    print("%\n", pointer.*);
    pointer = null;
    back := *(pointer.*);

    print("%\n", back == null);
    print("%\n", pointer.*);
    print("unreachable\n");
}

// Ours: how jaic faults on invalid arguments at run time
//= stdout
//| 7
//| true
//= stderr
