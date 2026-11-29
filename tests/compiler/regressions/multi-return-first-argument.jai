#import "Basic";

two :: () -> int, string {
    return 7, "x";
}

one :: (a: int) -> int {
    return a * 2;
}

main :: () {
    assert(one(two()) == 14);
    print("ok\n");
}
