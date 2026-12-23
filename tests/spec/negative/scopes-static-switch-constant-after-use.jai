// A case of a `#if ==` declares into the block around it too.
#import "Basic";

K :: 7;
MODE :: 1;

main :: () {
    print("%\n", K);
    #if MODE == {
        case 1;
            K :: 5;
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this `#if` declares `K`"
