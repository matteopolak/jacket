// With the module imported unnamed, `free(*re)` and `copy(*re)` reach the regex's overloads, not
// Basic's `free(*void)`.
#import "Basic";
#import "Extensions/Regex";

main :: () {
    re, error := compile("a+");

    assert(error.kind == .NONE);

    other := copy(*re);

    free(*re);
    assert(re.engine == null, "free(*re) did not release the regex");
    assert(is_match(*other, "caab"), "the copy outlives the original");

    free(*other);
    assert(other.engine == null, "free(*other) did not release the copy");
    free(*other); // a second free is harmless

    print("ok\n");
}

//= stdout
//| ok
