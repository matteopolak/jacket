// A failed compile-time check is a compile error.
#import "Basic";

#assert 1 + 1 == 3;

main :: () {
    print("done\n");
}

// test.mode: "check-fail"
// test.diagnostic_contains: "#assert failed: `1 + 1 == 3` is false"
