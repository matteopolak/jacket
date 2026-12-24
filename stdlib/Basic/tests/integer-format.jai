#import "Basic";

main :: () {
    assert(type_info(FormatInt).name == "FormatInt");
    assert(sprint("%", formatInt(-9223372036854775807 - 1)) == "-9223372036854775808");
    assert(sprint("%", formatInt(cast(u64) 0xffffffffffffffff, base = 16)) == "ffffffffffffffff");
    assert(sprint("%", formatInt(5, base = 2, minimum_digits = 8)) == "00000101");
    assert(sprint("%", formatInt(1234567, digits_per_comma = 3, comma_string = ",")) == "1,234,567");
    assert(sprint("%", formatInt(-12, minimum_digits = 4, padding = cast(u8) 32)) == "-  12");
    assert(sprint("%", formatInt(0)) == "0");
    assert(sprint("%", formatInt(cast(s8) -1, base = 16)) == "ff");
    assert(sprint("%", formatInt(63, base = 64)) == ".");
    assert(sprint("%", formatInt(62, base = 63)) == "_");
    assert(sprint("%", formatInt(64, base = 64)) == "10");
    padded := sprint("%", formatInt(1, minimum_digits = 100));

    defer free(padded);
    assert(padded.count == 100 && padded[0] == 48 && padded[99] == 49);

    grouped := sprint("%", formatInt(5, minimum_digits = 70, digits_per_comma = 3, comma_string = ","));

    defer free(grouped);
    assert(grouped.count == 70 + 23 && grouped[grouped.count - 1] == 53, "%", grouped);
    print("ok\n");
}

// Cites: [@mimhufford/adventofcode, 2015/2015.jai:7], [@arjenwitteveen/jai-midi, module.jai:146]
//= stdout
//| ok
//= stderr
