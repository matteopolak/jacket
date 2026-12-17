#import "Basic";

Pool :: struct {
    slots: [..] int;
}

free :: (pool: *Pool) {
    array_free(pool.slots);
    free(cast(*void) pool);
}

countdown :: (n: int) {
    if n <= 0 return;
    countdown(n - 1);
}

guarded :: (n: int) -> int {
    if n == 0 return 0;
    return n + guarded(n - 1);
}

short_circuit :: (n: int) -> bool {
    return n == 0 || short_circuit(n - 1);
}

one_branch :: (flag: bool) {
    if flag {
        one_branch(false);
    }
}

one_arm :: (n: int) -> int {
    return ifx n > 0 then one_arm(n - 1) else 0;
}

in_loop :: (n: int) {
    while n > 0 {
        in_loop(n - 1);
        break;
    }
}

different :: (n: int) -> int {
    return n;
}

different :: (s: string) -> int {
    return different(s.count);
}

main :: () {
    countdown(3);
    guarded(3);
    short_circuit(3);
    one_branch(true);
    one_arm(3);
    in_loop(1);
    different("a");
}
