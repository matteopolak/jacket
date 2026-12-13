#import "Basic";

add :: (a: int, b: int) -> int {
    return a + b;
}

main :: () {
    print("2 + 3 = %\n", add(2, 3));
}
