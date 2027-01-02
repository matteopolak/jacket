#import "Basic";

fail :: (n: int) {
    values: [3] int;
    print("%\n", values[n]);
}

main :: () {
    fail(5);
}
