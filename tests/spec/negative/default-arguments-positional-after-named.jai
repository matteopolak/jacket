// Once one argument is named, all later arguments must be named too.
#import "Basic";

describe :: (a: int, b := 2, c := 3) -> int {
    return a + b + c;
}

main :: () {
    print("%\n", describe(1, b = 5, 7));
}
