#import "Basic";

fact :: (n: s64) -> s64 {
    if n <= 1 return 1;
    return n * fact(n - 1);
}

with_defer :: () -> s64 {
    value := 1;
    defer value += 100;
    value += 2;
    return value;
}

driver :: () -> s64 {
    a := fact(3);
    b := with_defer();
    return a + b;
}

RESULT :: #run driver();

main :: () {
    print("%\n", RESULT);
}
