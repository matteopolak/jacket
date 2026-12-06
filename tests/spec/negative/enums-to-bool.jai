#import "Basic";

Rank :: enum {
    FIRST;
    SECOND;
}

main :: () {
    r := Rank.SECOND;
    b: bool = r;
    print("%\n", b);
}
