// Parameters are separated by commas; a semicolon is not valid in the list.
#import "Basic";

add :: (a: int; b: int) -> int {
    return a + b;
}

main :: () {
    print("%\n", add(1, 2));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `)` to end the parameter list, found `;`"
