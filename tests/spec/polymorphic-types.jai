// Conformance checks for docs/spec/polymorphism/polymorphic-types.md.
#import "Basic";

// Type variables: the first `$T` fixes the type, which then checks the other parameters and the
// return type.
add :: (p: $T, q: T) -> T {
    return p + q;
}

// The same variable may appear in several parameters and in the result.
both :: (a: $A, b: $B) -> A, B {
    return a, b;
}

// A restriction `$T/Base` requires the matched struct to relate to `Base`.
Shape :: struct {
    sides: int;
}

Square :: struct {
    #as using base: Shape;
    size: int;
}

shape_sides :: (s: $T/Shape) -> int {
    return s.sides;
}

// Polymorphic types: a procedure call instantiates a struct, and the arguments may come in any order.
Pair :: struct(A: Type, B: Type) {
    first: A;
    second: B;
}

make_pair :: (a: $A, b: $B) -> Pair(A, B) {
    return .{ a, b };
}

swap :: (p: Pair($A, $B)) -> Pair(B, A) {
    return .{ p.second, p.first };
}

// Array dimensions take part in matching polymorph variables.
count_of :: (a: [$N] $T) -> int {
    return N;
}

// Autopoly: a bare polymorphic struct as a parameter type is supplied with its arguments by the call.
Bag :: struct(T: Type) {
    items: [4] T;
    used: int;
}

bag_used :: (b: Bag) -> int {
    return b.used;
}

element_size :: (b: *Bag) -> int {
    return size_of(type_of(b.items[0]));
}

// A parameter typed with a struct whose parameters all have defaults still accepts an instance
// with other arguments; a variable of the bare name has the defaults.
Defaulted :: struct(T: Type = int) {
    v: T;
}

takes_defaulted :: (d: Defaulted) -> int {
    return size_of(type_of(d.v));
}

main :: () {
    // Type variables.
    assert(add(1, 2) == 3 && add(1.5, 2.0) == 3.5, "$T fixes the type");
    #assert type_of(add(cast(u8) 1, 2)) == u8;
    x, y := both(1, "s");

    assert(x == 1 && y == "s", "two variables");

    // Restrictions.
    sq := Square.{ size = 2 };
    sq.sides = 4;
    shp := Shape.{ 3 };

    assert(shape_sides(sq) == 4 && shape_sides(shp) == 3, "a struct or one with it as an #as base");

    // Polymorphic types.
    p := make_pair(1, "one");

    #assert type_of(p) == Pair(int, string);
    q := swap(p);

    #assert type_of(q) == Pair(string, int);
    assert(q.first == "one" && q.second == 1, "a procedure builds the swapped instance");
    named: Pair(B = float, A = int);

    #assert type_of(named.first) == int && type_of(named.second) == float;
    #assert Pair(int, float) == Pair(A = int, B = float);

    // Array dimensions.
    arr: [5] u8;

    assert(count_of(arr) == 5 && count_of(float.[1, 2]) == 2, "N from the array's length");

    // Autopoly.
    ints: Bag(int);
    ints.used = 3;
    strs: Bag(string);

    assert(bag_used(ints) == 3 && bag_used(strs) == 0, "one parameter, any instance");
    assert(element_size(*ints) == 8 && element_size(*strs) == 16, "the instance is known inside");
    d: Defaulted;

    assert(takes_defaulted(d) == 8, "defaults when every parameter has one");

    narrow: Defaulted(u8);

    assert(takes_defaulted(narrow) == 1, "another instance is accepted");

    print("ok\n");
}
