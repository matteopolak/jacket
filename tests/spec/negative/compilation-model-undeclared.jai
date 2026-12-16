// A name that no declaration introduces is reported once every file has been read.
#import "Basic";

main :: () {
    print("%\n", never_declared_anywhere);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "unknown identifier `never_declared_anywhere`"
