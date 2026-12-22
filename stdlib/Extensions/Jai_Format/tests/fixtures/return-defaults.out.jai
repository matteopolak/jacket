// A named return value of a procedure type may have a default, and the list goes on after the
// whole expression.
numbers :: (
    a: () -> x := 1,
    b: () -> x: int = size_of(int) * 2,
    c: () -> x: int = (1 + 2) * 3,
    n: int,
) {}

casts :: (
    a: () -> x := cast(u8) 3,
    b: () -> x := cast,no_check(u8) 300,
    c: () -> x: u8 = xx,trunc 300,
    n: int,
) {}

values :: (
    a: () -> c: Color = .RED,
    b: () -> v: Vector3 = .{ 1, 2, 3 },
    c: () -> p := context.allocator.data.*,
    n: int,
) {}

arrays :: (
    a: () -> g := [1, 2],
    b: () -> g := [1, 2][0],
    c: () -> g: [] int = .[1, 2],
    n: int,
) {}

lambdas :: (
    a: () -> f := x => x,
    b: () -> f := inline x => x,
    n: int,
) {}

bodies :: (
    a: () -> f := x => {
        return x;
    },
    n: int,
) {}

directives :: (
    a: () -> c: u8 = #char "a",
    b: () -> x := #run compute(),
    c: () -> x := #run,stallable compute(),
    n: int,
) {}

blocks :: (
    a: () -> x := #run {
        return 1;
    },
    n: int,
) {}
