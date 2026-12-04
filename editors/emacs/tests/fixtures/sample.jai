// A line comment.
/* A block comment /* nested */ still a comment */
#import "Basic";

Vec :: struct($T: Type) {
    x: T;
    y: T;
}

add :: (a: int, b: int) -> int {
    s := "tab\t%";
    n := 0xFF + 1_000 + 1.5e3;
    if a > b return cast,trunc(a);
    return a + b;
}

text :: #string END
    if inside the body
END

main :: () {
    @note
    print("%\n", add(1, 2));
}
