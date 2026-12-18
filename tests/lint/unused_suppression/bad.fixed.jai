#import "Basic";

scale :: (a: int) -> int {
    // jailint: allow(unused_variable)
    spare := 4;

    // jailint: allow(unused_variable)
    leftover := 2;

    total := a * 2;

    return total;
}

shift :: (a: int) -> int {
    return a + 1;
} @jailint_allow(unused_variable)

main :: () {
    print("%\n", scale(2) + shift(3));
}
