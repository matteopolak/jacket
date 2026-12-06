#import "Basic";

provides_one :: () -> int {
    return 1;
}

main :: () {
    a, b := provides_one();
}
