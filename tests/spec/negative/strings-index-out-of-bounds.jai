// Debug builds check an index into a string against its count.
#import "Basic";

main :: () {
    text := "abc";
    index := 3;

    print("%\n", text[index]);
}

// test.mode: "fault"
// test.exit_code: 1
// test.error_contains: "array bounds check failed: index 3 is outside an array of 3 elements"
