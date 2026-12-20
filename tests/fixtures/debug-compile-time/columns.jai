#import "Basic";

one :: () -> s64 { return 1; }
two :: () -> s64 { return 2; }

driver :: () -> s64 {
    a := one(); b := two();
    return a + b;
}

RESULT :: #run driver();

main :: () {
    print("%\n", RESULT);
}
