// range_check_and_store fails, and stores nothing, when the value doesn't fit the target type.

#import "Basic";
#import "Reflection";

main :: () {
    a: s64;
    ok1 := range_check_and_store(cast(u64) 0xffff_ffff_ffff_ffff, cast(*Type_Info_Integer) type_info(s64), *a); // u64 max doesn't fit s64

    print("u64max->s64: ok=% (want false) a=%\n", ok1, a);
    b: u8;
    ok2 := range_check_and_store(cast(s64) -1, cast(*Type_Info_Integer) type_info(u8), *b); // -1 doesn't fit u8

    print("-1->u8: ok=% (want false) b=%\n", ok2, b);
    assert(!ok1);
    assert(!ok2);
    print("ok\n");
}
