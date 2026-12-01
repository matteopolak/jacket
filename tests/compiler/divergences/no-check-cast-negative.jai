// `cast,no_check` reinterprets its operand without a range check, so it can't fail one.

#import "Basic";

main :: () {
    b: u64 = cast,no_check(u32) (cast(s8) (-19)); // -19 as u32 is 4294967277, which widens to u64
    print("b = %\n", b);
    assert(b == 4294967277);
    print("ok\n");
}
