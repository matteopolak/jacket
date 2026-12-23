// Checks the rules of docs/spec/polymorphism/baking.md.
#import "Basic";

proc :: (x: int, y: int) -> int {
    return x * 10 + y;
}

multiplier :: (a: float, b: float) -> float {
    return a * b;
}

fill :: ($N: int, $T: Type, value: T) -> int {
    return N + cast(int) value;
}

Pair :: struct($T: Type, $N: int) {
    items: [N] T;
}

sum_pair :: (pair: Pair($T, $N)) -> T {
    total: T;
    for pair.items total += it;
    return total;
}

counter: int;

next_value :: (step: int, offset: int) -> int {
    counter += step;
    return counter + offset;
}

// Argument baking fixes some arguments: the result takes fewer arguments than the original.
with_x := #bake_arguments proc(x = 33);
with_y :: #bake_arguments proc(y = 4);

// Value baking of an argument that is not a compile-time parameter.
muller :: #bake_arguments multiplier(b = -9);

// Named arguments of a polymorphic procedure bake in any order.
as_float_four := #bake_arguments fill(N = 4, T = float);
as_float_four_swapped := #bake_arguments fill(T = float, N = 4);

// A bake that fixes only some polymorphic variables leaves a procedure polymorphic in the rest.
int_fill :: #bake_constants fill(T = int);

// A baked procedure is a new, separately compiled procedure, not a closure.
stepped :: #bake_arguments next_value(step = 2);

main :: () {
    // Argument baking: the remaining arguments are the original's, in order.
    assert(with_x(4) == 334);
    assert(with_y(7) == 74);

    // Value baking: the caller no longer supplies the baked value.
    assert(muller(2) == -18 && muller(-1) == 9);

    // Named arguments can come in any order.
    assert(as_float_four(1.0) == 5 && as_float_four_swapped(2.0) == 6);

    // Polymorphic baking: the variables left over come from the call.
    assert(int_fill(3, 5) == 8);
    assert(int_fill(7, 1) == 8);

    // The bake runs at compile time and the baked procedure calls the original body with the value fixed.
    assert(stepped(5) == 7);
    assert(stepped(5) == 9);

    // Baking structs: the struct's arguments are constants, and a bake supplies some of them.
    pair: Pair(int, 3);
    pair.items = .[1, 2, 3];
    assert(sum_pair(pair) == 6);
    Fixed :: Pair(float, 2);
    fixed: Fixed;
    fixed.items = .[1.5, 2];
    assert(sum_pair(fixed) == 3.5);

    // Partial struct bake: the arguments left over are given afterwards.
    Three :: #bake_constants Pair(N = 3);
    three: Three(float);

    three.items = .[1, 2, 3.5];
    assert(three.items.count == 3 && sum_pair(three) == 6.5);

    // An expression that evaluates to a constant can be baked.
    sum_ten :: #bake_arguments proc(x = 3 + 2 * 3);

    assert(sum_ten(1) == 91);
}
