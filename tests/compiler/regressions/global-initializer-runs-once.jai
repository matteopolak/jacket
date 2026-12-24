// The initializer of a global with no written type is evaluated once, to find both the type and
// the value.
// Ours: an initializer is one expression, so the procedures it calls run once.
#import "Basic";

#no_reset calls := 0;

next :: () -> int {
    calls += 1;
    return calls * 10;
}

plain := next();
run := #run next();
cast_down := cast(u8) next();
sum := next() + 1;
float_value := 1.5;
number := 7;
pointer := *number;

main :: () {
    assert(plain + run + cast_down + sum == 101);
    assert(type_of(plain) == int && type_of(run) == int && type_of(cast_down) == u8);
    assert(type_of(float_value) == float32 && float_value == 1.5);
    assert(pointer.* == 7);
    print("ok\n");
}
