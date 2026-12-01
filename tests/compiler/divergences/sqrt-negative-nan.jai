// sqrt of a negative number is NaN, as IEEE 754 defines it; it is not an error.

#import "Basic";
#import "Math";

main :: () {
    x := -1.0;
    r := sqrt(x); // NaN, and the program goes on

    print("sqrt(-1) = %\n", r);
    assert(r != r); // only NaN differs from itself
    print("ok\n");
}
