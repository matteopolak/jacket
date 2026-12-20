// Ours: the Embedded module's 32-bit multiply for AVR, checked against products worked out by hand.
#import "Basic";
Embedded :: #import "Extensions/Embedded";
Board :: #import "Extensions/Embedded/Boards/Arduino_Uno";

// `multiply_32` is the `__mulsi3` LLVM calls for a 32-bit multiply on AVR. The products are the low
// 32 bits, worked out by hand. Each prints `.` when it matches and `x` when it does not.
check :: (got: u32, want: u32) {
    write_string(ifx got == want then "." else "x");
}

// The inputs come from RAM so the compiler cannot fold the multiplications.
inputs: [4] u32 = .[123456789, 987654321, 0xffffffff, 65535];

main :: () {
    check(Embedded.multiply_32(0, 12345), 0);
    check(Embedded.multiply_32(12345, 1), 12345);
    check(Embedded.multiply_32(65535, 65537), 0xffffffff);
    check(Embedded.multiply_32(0x80000000, 2), 0);
    check(Embedded.multiply_32(0xffffffff, 0xffffffff), 1);
    check(Embedded.multiply_32(inputs[0], inputs[1]), 0xfbff5385);

    // The operator reaches the same routine.
    check(inputs[0] * inputs[1], 0xfbff5385);
    check(inputs[2] * inputs[2], 1);
    check(inputs[3] * 65537, 0xffffffff);
    write_string("\n");
}

#program_export "jai_start"
reset :: () #c_call #no_context {
    Board.start(main);
}
