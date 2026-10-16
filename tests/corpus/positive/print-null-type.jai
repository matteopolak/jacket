// Default Type values denote void, including record fields.
#import "Basic";

Tagged :: struct {
    tag: Type;
    value: s64;
}

main :: () {
    t: Type;
    print("%\n", t);
    x: Tagged;
    print("%\n", x);
}
