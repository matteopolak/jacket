// Conformance checks for docs/spec/polymorphism/polymorphic-structs.md.
#import "Basic";

// Declaration: a struct with parameters is a type-valued function; parameters may be values.
Grid :: struct(T: Type, W: int, H: int) {
    cells: [W * H] T;
}

// A polymorphic parameter is written with `$`, as for procedures: `sample` fixes T.
Holder :: struct(sample: $T) {
    value: T;
}

Fixed :: struct(shape: [$N] $T) {
    items: [N] T;
}

// A pointer type is a type argument.
Link :: struct(Target: Type) {
    to: Target;
}

// The body sees its arguments as constants and `#this` as the struct being built.
Sized :: struct(N: int) {
    data: [N] u8;
    count :: N;
    Self :: #this;
}

// Parameters with defaults: adding some to a struct leaves the places that name it unchanged.
Counter :: struct(Step: int = 1) {
    n: int;
}

next :: (c: Counter) -> int {
    return c.n + c.Step;
}

// Procedure headers: a bare struct name matches every instantiation.
total_cells :: (g: Grid) -> int {
    return g.cells.count;
}

// A struct with no parameters may hold a constant procedure that is polymorphic.
Tools :: struct {
    id: int;
    twice :: (x: $T) -> T {
        return x + x;
    }
}

// A polymorphic struct whose parameters all have defaults names that instance, so it has a size.
Defaulted :: struct(N := 4) {
    items: [N] s32;
}

main :: () {
    #assert size_of(Defaulted) == 16 && size_of(Defaulted) == size_of(Defaulted(4));
    // Declaration and parameters.
    g: Grid(int, 3, 2);

    assert(g.cells.count == 6 && g.W == 3 && g.H == 2, "parameters are constants of the instance");
    #assert type_of(g.cells[0]) == int;
    h: Holder(2.5);

    #assert type_of(h.value) == float64;
    fx: Fixed(int.[1, 2, 3, 4]);

    assert(fx.items.count == 4, "N bound from the array argument");
    l: Link(*int);
    n := 5;

    l.to = *n;

    assert(l.to.* == 5, "a pointer type is an argument");

    // Meaning and constants block.
    s: Sized(16);

    assert(s.data.count == 16 && Sized(16).count == 16, "the body uses its arguments");
    #assert Sized(16).Self == Sized(16);

    // Defaults.
    c: Counter;

    assert(next(c) == 1 && next(Counter(5).{ n = 1 }) == 6, "a default fills the omitted parameter");

    // Instantiation: the same arguments give the same type, different ones do not.
    #assert Grid(int, 2, 2) == Grid(int, 2, 2);
    #assert Grid(int, 2, 2) != Grid(int, 2, 3);
    #assert Grid(T = int, W = 2, H = 2) == Grid(int, 2, 2);

    // Procedure headers.
    assert(total_cells(g) == 6 && total_cells(Grid(u8, 4, 4).{}) == 16, "a bare name takes any instance");

    // Non-polymorphic structs.
    t: Tools;

    assert(t.twice(3) == 6 && Tools.twice(2.5) == 5.0, "a polymorphic constant procedure in a plain struct");

    print("ok\n");
}
