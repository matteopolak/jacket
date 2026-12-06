#import "Basic";

Rank :: enum {
    FIRST;
    SECOND;
}

Other :: enum {
    ZERO;
    ONE;
}

main :: () {
    r: Rank = Other.ONE;
    print("%\n", r);
}
