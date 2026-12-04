#import "Basic";

// Leaves the procedure that called it when `ok` is false.
require :: (ok: bool) #expand {
    if !ok return,invoker false;
}

// Leaves its invoker with two results.
fail_with :: (message: string) #expand {
    return,invoker 0, message;
}

// A one-line macro whose whole body is the return.
give_up :: () #expand {
    return,invoker -1;
}

positive :: (x: int) -> bool {
    require(x > 0);
    return true;
}

parse :: (text: string) -> int, string {
    if text == "" fail_with("empty");
    return text.count, "";
}

first :: () -> int {
    give_up();
    return 1;
}

main :: () {
    value, message := parse("");
    print("% % % % %\n", positive(3), positive(-3), value, message, first());
}
