// string_to_int reports failure for a number that doesn't fit s64 instead of wrapping.

#import "Basic";

main :: () {
    v, ok, rem := string_to_int("9223372036854775808"); // 2^63, one past the s64 maximum
    print("v=% ok=% (want false) rem=\"%\"\n", v, ok, rem);
    assert(!ok);
    print("ok\n");
}
