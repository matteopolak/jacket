#import "Basic";

main :: () {
    for 0..10 by 2 {
        print("%\n", it);
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected `;` after statement, found number"
