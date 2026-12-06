#import "Basic";

Rank :: enum {
    FIRST;
    SECOND;
}

main :: () {
    r := Rank.THIRD;
    print("%\n", r);
}
