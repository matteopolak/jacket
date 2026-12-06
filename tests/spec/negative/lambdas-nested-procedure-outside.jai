#import "Basic";

outer :: () {
    hidden :: () -> int {
        return 1;
    }
}

main :: () {
    outer();
    print("%\n", hidden());
}
