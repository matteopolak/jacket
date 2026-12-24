// Ours: enum values with the top bit set, bounds too wide for the value's type, and leading spaces or overflow in
// parsed text.
#import "Basic";
R :: #import "Reflection";

Wide :: enum u64 {
    NONE;
    TOP :: 0xffff_ffff_ffff_ffff;
}

main :: () {
    wide := Wide.TOP;
    info := cast(*Type_Info_Enum) type_info(Wide);
    read := R.get_enum_value(*wide, info);

    assert(cast,no_check(u64) read == 0xffff_ffff_ffff_ffff);

    target: int;
    byte: u8 = 200;
    stored, low, high := R.range_check_and_store(byte, cast(*Type_Info_Integer) type_info(int), *target);

    assert(stored && target == 200 && low == 0 && high == 255);

    narrow: s8 = -5;
    medium: s32;
    ok, least, most := R.range_check_and_store(narrow, cast(*Type_Info_Integer) type_info(s32), *medium);

    assert(ok && medium == -5 && least == -128 && most == 127);
    ok, least, most = R.range_check_and_store(narrow, cast(*Type_Info_Integer) type_info(u64), *target);
    assert(!ok && least == 0 && most == 127);

    number: int;
    flag: bool;
    rest := "5 true  false";

    assert(R.set_value_from_string(number, *rest) && number == 5);
    assert(R.set_value_from_string(flag, *rest) && flag);
    assert(R.set_value_from_string(flag, *rest) && !flag && !rest.count);

    single: float32 = 2;

    assert(!R.set_value_from_string(single, "1e100") && single == 2);
    assert(!R.set_value_from_string(single, "-1e100") && single == 2);
    double: float64 = 2;

    assert(!R.set_value_from_string(double, "1e999") && double == 2);
    assert(R.set_value_from_string(single, "3.4028234e38") && single > 0);
    assert(R.set_value_from_string(double, "1e100") && double == 1.0e100);
    print("ok\n");
}

//= stdout
//| ok
