#import "Basic";

main :: () {
    for (i := 0; i < 3; i += 1) {
        print("%\n", i);
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `)` to end the parameter list, found `;`"
