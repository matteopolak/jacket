// Ours: an overflow that is not fatal prints the operation, its operands and their type, and runs on
#import "Basic";

main :: () {
    file := "checked.jai".data;

    // Bit 0x4000 says signed, bits 7 and 8 the operation, the low bits the size in bytes.
    __arithmetic_overflow(2147483647, 1, 0x4000 | (1 << 7) | 4, 16, file);
    __arithmetic_overflow(0, 1, (2 << 7) | 1, 17, file);
    __arithmetic_overflow(-9223372036854775807, 2, 0x4000 | (3 << 7) | 8, 18, file);
    __arithmetic_overflow(65535, 2, 2, 19, file);

    print("ran on\n");
}

//= stdout
//| ran on
//= stderr
//| checked.jai:16: arithmetic overflow computing 2147483647 + 1 as s32
//| checked.jai:17: arithmetic overflow computing 0 - 1 as u8
//| checked.jai:18: arithmetic overflow computing -9223372036854775807 * 2 as s64
//| checked.jai:19: arithmetic overflow computing 65535 ? 2 as u16
//= exit 0
