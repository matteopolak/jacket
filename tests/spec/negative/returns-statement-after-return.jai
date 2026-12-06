#import "Basic";

after :: () -> int {
    return 1;
    x := 2;
}

main :: () {
    after();
}
