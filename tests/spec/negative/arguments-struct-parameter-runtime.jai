// A struct parameter is resolved during compilation, so a run-time value cannot be one.
#import "Basic";

Buffer :: struct($N: int) {
    data: [N] u8;
}

main :: () {
    count := 4;
    buffer: Buffer(count);

    print("%\n", buffer.data.count);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "cannot use local `count` in a compile-time expression"
