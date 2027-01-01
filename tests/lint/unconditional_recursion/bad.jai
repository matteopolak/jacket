#import "Basic";

Pool :: struct {
    slots: [..] int;
}

free :: (pool: *Pool) {
    array_free(pool.slots);
    free(pool);
}

forever :: (n: int) -> int {
    total := n + 1;
    return forever(total);
}

either :: (flag: bool) {
    if flag {
        either(false);
    } else {
        either(true);
    }
}

in_condition :: (n: int) {
    if either_value(n) > 0 {
        print("positive\n");
    }
}

either_value :: (n: int) -> int {
    return n + either_value(n - 1);
}

pushes :: () {
    push_context {
        pushes();
    }
}

compiled :: () {
    #if true {
        compiled();
    }
}

main :: () {
    pool := New(Pool);

    free(pool);
    forever(1);
    either(true);
    in_condition(1);
    pushes();
    compiled();
}
