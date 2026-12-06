// Parameters are separated by commas; a semicolon is not valid in the list.
#import "Basic";

add :: (a: int; b: int) -> int {
    return a + b;
}

main :: () {
    print("%\n", add(1, 2));
}
