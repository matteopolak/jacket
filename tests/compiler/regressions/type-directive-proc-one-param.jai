// `#type (*T)` is a procedure type with one unnamed `*T` parameter, not a parenthesized type.
Unload :: #type (*int);
Count :: #type (int, int) -> int;
unload_count := 0;

drop :: (p: *int) {
    unload_count += p.*;
}

program_result :: () -> s64 {
    f: Unload = drop;
    x := 5;

    f(*x);

    g: Count = (a: int, b: int) -> int {
        return a + b;
    };

    return ifx unload_count == 5 && g(1, 2) == 3 then 0 else 1;
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";
// Cites: [@jblow-2018-02-05-super-stream-sunday-q-compiler-debugging, 3:17:36]
