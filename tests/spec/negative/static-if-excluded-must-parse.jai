#import "Basic";

main :: () {
    #if false {
        x := ;
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "expected expression, found `;`"
