// A parameter cannot be given both by position and by name.
#import "Basic";

describe :: (a: int, b := 2) -> int {
    return a + b;
}

main :: () {
    print("%\n", describe(1, a = 3));
}
