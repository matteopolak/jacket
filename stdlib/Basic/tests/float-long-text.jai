// Ours: digits past the ones that can decide the rounding still count towards the size of a number and
// break a tie, and a very long text is read in time linear in its length (a quadratic reader does not
// finish this in the time a test has).
#import "Basic";

LENGTH :: 2_000_000;

long :: (head: string, fill: u8, count: int, tail := "") -> string {
    builder: String_Builder;

    append(*builder, head);
    for 1..count append(*builder, fill);

    append(*builder, tail);

    return builder_to_string(*builder,, temp);
}

check :: (text: string, expected: float64) {
    value, ok, rest := string_to_float64(text);

    assert(ok && rest.count == 0 && value == expected, "% characters gave %", text.count, value);
}

main :: () {
    // Halfway between 1 and the next float64: ties go to 1, and any later digit rounds up.
    half := "1.00000000000000011102230246251565404236316680908203125";

    check(long(half, #char "0", LENGTH), 1);
    check(long(half, #char "0", LENGTH, "1"), 0h3ff00000_00000001);
    // The same halfway point written as a whole number with a negative exponent.
    check(long("100000000000000011102230246251565404236316680908203125", #char "0", LENGTH, "1e-2000054"), 0h3ff00000_00000001);
    check(long("1", #char "0", LENGTH, "e-2000000"), 1);
    check(long("0.", #char "0", LENGTH, "25e2000001"), 2.5);
    check(long("0.", #char "3", LENGTH), 1.0 / 3.0);
    check(long("", #char "7", LENGTH), 0h7ff00000_00000000);
    check(long("0x1.", #char "0", LENGTH, "1p0"), 1);
    check(long("0x1.00000000000008", #char "0", LENGTH), 1);
    check(long("0x1.00000000000008", #char "0", LENGTH, "1"), 0h3ff00000_00000001);
    check(long("0x1", #char "0", LENGTH, "p-8000000"), 1);

    value, ok, rest := string_to_float(long("1.000000059604644775390625", #char "0", LENGTH, "1"));

    assert(ok && rest.count == 0 && value == 0h3f800001);
    print("ok\n");
}

//= stdout
//| ok
