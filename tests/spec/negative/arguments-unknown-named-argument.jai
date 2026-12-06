// A named argument that matches no parameter is rejected.
#import "Basic";

add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    print("%\n", add(a = 1, c = 2));
}
