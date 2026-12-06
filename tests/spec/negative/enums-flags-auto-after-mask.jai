#import "Basic";

Bits :: enum_flags {
    MASK :: 3;
    NEXT;
}

main :: () {
    print("%\n", Bits.NEXT);
}
