// A name that is not found shows the closest name that is declared.
#import "Basic";

main :: () {
    target_angle := 1;
    x := target_angel;
    print("%\n", x);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "a similar name exists: `target_angle`"
