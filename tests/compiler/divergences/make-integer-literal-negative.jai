// make_integer_literal takes an s64, so a negative value gives a literal with its sign recorded.

#import "Basic";
#import "Compiler";

check :: () {
    lit := make_integer_literal(-13); // _s64 is -13 and MINUS_SIGN is set
    pos := make_integer_literal(13);

    print("-13: _s64=% (want -13) _u64=% flags=%\n", lit._s64, lit._u64, lit.value_flags);
    print("-13 has MINUS_SIGN: % (want true)\n", (lit.value_flags & .MINUS_SIGN) != 0);
    print("13 has MINUS_SIGN: % (want false)\n", (pos.value_flags & .MINUS_SIGN) != 0);
    assert(lit._s64 == -13);
    assert((lit.value_flags & .MINUS_SIGN) != 0);
    assert((pos.value_flags & .MINUS_SIGN) == 0);
}

#run check(); // at compile time, then at run time in main

main :: () {
    check();
    print("ok\n");
}
