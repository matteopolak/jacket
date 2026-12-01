// An integer can be compared with a float, since it can already be added to one: the integer
// converts to float.

#import "Basic";

oi: s64 = 1;
FLAG :: cast(s32) 3 == 3.0; // a constant comparison of an int and a float

main :: () {
    sum := 1.5 + oi; // arithmetic converts oi to float

    print("% % % %\n", sum, 7.5 == oi, oi < 2.0, FLAG); // so comparisons convert it the same way
    assert(sum == 2.5);
    assert(!(7.5 == oi) && oi < 2.0 && FLAG);
    print("ok\n");
}
