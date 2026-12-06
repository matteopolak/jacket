#import "Basic";

apply :: (f: () -> int) -> int {
    return f();
}

main :: () {
    base := 5;
    print("%\n", apply(() -> int {
        return base + 1;
    }));
}
