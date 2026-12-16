#import "Basic";

main :: () {
    divisor := 0;
    print("%\n", 100 / divisor);
}

// test.mode: "fault"
// test.exit_code: 1
// test.error_contains: "integer division by zero"
