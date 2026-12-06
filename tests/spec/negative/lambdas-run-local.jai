#import "Basic";

main :: () {
    base := 5;
    value :: #run (() -> int {
        return base;
    })();

    print("%\n", value);
}
