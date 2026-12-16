// A checked cast to a type that cannot hold the value fails when the program runs.
#import "Basic";

main :: () {
    value := 300;
    narrow := cast(u8) value;

    print("%\n", narrow);
}

// test.mode: "fault"
// test.exit_code: 1
// test.error_contains: "cast of 300 to `u8` overflows"
