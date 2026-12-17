// `hex_digit` agrees with `parse_uint` in base 16 on every byte.
#import "Basic";
Text :: #import "Extensions/Text";

main :: () {
    for byte: 0..255 {
        digit := Text.hex_digit(cast(u8) byte);
        text := string.{ 1, *(cast(u8) byte) };
        value, ok := Text.parse_uint(text, 16);

        if ok {
            assert(digit == cast(int) value, "byte % is the digit %, not %", byte, value, digit);
        } else {
            assert(digit == -1, "byte % is not a digit but gave %", byte, digit);
        }
    }

    assert(Text.hex_digit(#char "0") == 0 && Text.hex_digit(#char "9") == 9);
    assert(Text.hex_digit(#char "a") == 10 && Text.hex_digit(#char "F") == 15);
    assert(Text.hex_digit(#char "/") == -1 && Text.hex_digit(#char ":") == -1 && Text.hex_digit(#char "@") == -1 && Text.hex_digit(#char "`") == -1);

    print("ok\n");
}

//= stdout
//| ok
//= stderr
