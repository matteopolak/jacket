// Reflection reads 128-bit integers from text into s128 and u128 values, without the 64-bit range check, and leaves
// the value alone when the text is not a number.
#import "Basic";
R :: #import "Reflection";

main :: () {
    signed: s128 = 7;
    cursor := "-170141183460469231731687303715884105728tail";

    assert(R.set_value_from_string(signed, *cursor));
    low := -(cast(s128) 1 << 126) - (cast(s128) 1 << 126);

    print("s128 low: %\n", signed == low);
    print("rest: %\n", cursor);
    assert(signed == low && cursor == "tail");

    cursor = "170141183460469231731687303715884105727tail";
    assert(R.set_value_from_string(signed, *cursor));
    high := (cast(s128) 1 << 126) - 1 + (cast(s128) 1 << 126);

    print("s128 high: %\n", signed == high);
    assert(signed == high && cursor == "tail");

    unsigned: u128 = 9;

    cursor = "340282366920938463463374607431768211455tail";
    assert(R.set_value_from_string(unsigned, *cursor));
    top := ~cast(u128) 0;

    print("u128 top: %\n", unsigned == top);
    assert(unsigned == top && cursor == "tail");

    before := signed;

    assert(!R.set_value_from_string(signed, "not a number"));
    print("unchanged: %\n", signed == before);
    assert(signed == before);

    wide: u128 = 5;

    assert(!R.set_value_from_string(wide, "abc"));
    assert(wide == 5);
    assert(R.set_value_from_string(wide, "18446744073709551616"));
    print("above u64: %\n", wide == (cast(u128) 1 << 64));
    assert(wide == (cast(u128) 1 << 64));
}

// Cites: [@kevinw/jaitro, src/config.jai:50]
//= stdout
//| s128 low: true
//| rest: tail
//| s128 high: true
//| u128 top: true
//| unchanged: true
//| above u64: true
