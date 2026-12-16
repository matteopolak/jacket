// A case label must be known at compile time.
#import "Basic";

main :: () {
    limit := 3;
    value := 3;

    if value == {
        case limit; print("limit\n");
        case 4; print("four\n");
    }
}

// test.mode: "check-fail"
// test.diagnostic_contains: "Conditions listed by 'case' must be constant."
