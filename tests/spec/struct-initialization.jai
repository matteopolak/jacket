// Conformance for docs/spec/structs/struct-initialization.md.
#import "Basic";

Vec :: struct {
    x: float;
    y: float;
}

Vec3 :: struct {
    x: float = 1;
    y: float = 2;
    z: float = 3;
}

Outer :: struct {
    id: int;
    inner: Vec;
    name: string;
}

Input :: struct {
    scan: u16;
    flags: u32;
    extra: *void;
}

Flags :: struct {
    first_move := true;
    quiet := false;
    count: int = 4;
}

// Distinct declarations with different defaults are different types.
Flags_Other :: struct {
    first_move := false;
    quiet := false;
    count: int = 4;
}

// Constant literals.
ORIGIN :: Vec.{ 1, 2 };
TABLE :: Vec.[.{ 1, 2 }, .{ 3, 4 }];
WORDS: [3] string : string.["url/url", "text/uri-list", "text/plain"];

Either :: union {
    small: u8;
    big: u64;
}

Extent :: struct {
    width, height: int;
    inner: Vec;
}

Defaulted_Outer :: struct {
    inner: Defaulted_Inner;
    count := 42;
    label := "hi";
    zero: int;
}

Defaulted_Inner :: struct {
    ratio: float = 0.5;
    size := 7;
}

// An untyped array literal can initialize a typed constant.
SMALL_NUMBERS: [3] int : [1, 2, 3];

// A member marked uninitialized takes no default; the others keep theirs.
Partly_Uninitialized :: struct {
    kept := 12;
    scratch: [4] int = ---;
}

make_extent :: (w: int) -> Extent {
    return { w, w * 2, { 1, 2 } };
}

take :: (v: Vec) -> float {
    return v.x + v.y;
}

make_input :: (bind_scan: s32, flags: u32) -> Input {
    return Input.{ cast(u16) bind_scan, flags, null };
}

main :: () {
    // Declarations: `:=` takes its type from the initializer.
    count := 7;
    flag := true;
    name := "text";

    assert(type_of(count) == s64 && type_of(flag) == bool && type_of(name) == string, "inferred declarations");

    // Struct literal forms: a typed literal makes a new value.
    a := Vec.{ 1, 2 };
    b := Vec.{ 3, 4 };

    assert(a.x == 1 && a.y == 2 && b.x == 3, "typed literal");
    assert(make_input(65, 3).scan == 65 && make_input(65, 3).flags == 3, "typed literal with a cast element");

    // The braces need no dot when a declaration, an assignment or a member fixes the type.
    c: Vec = { 5, 6 };
    c = { 7, 8 };
    o := Outer.{ id = 1, inner = { 9, 10 }, name = "o" };

    assert(c.x == 7 && c.y == 8 && o.inner.x == 9 && o.inner.y == 10, "braces without a dot");
    arr := Vec.[{
        1, 2
    }, { 3, 4 }];

    assert(arr.count == 2 && arr[1].y == 4, "braces as array elements");

    // Fields: positional literals follow member order; named fields in any order.
    p := Vec3.{ 4, 5, 6 };

    assert(p.x == 4 && p.y == 5 && p.z == 6, "positional");
    q := Vec3.{ z = 9, x = 7 };

    assert(q.x == 7 && q.y == 2 && q.z == 9, "named fields in any order, omitted ones take defaults");
    only := Vec3.{ y = 0 };

    assert(only.x == 1 && only.y == 0 && only.z == 3, "a literal may set only some members");
    nested := Outer.{ inner = Vec.{ 1, 2 } };

    assert(nested.inner.y == 2 && nested.name == "", "a nested struct set by a literal");

    // Braces as a return value, and a positional literal of a union sets its first member.
    ex := make_extent(3);

    assert(ex.height == 6 && ex.inner.y == 2, "braces as a return value");
    either := Either.{ 5 };

    assert(either.small == 5, "a positional union literal");
    ex = {};
    ex = { width = 5 };
    assert(ex.width == 5 && ex.height == 0, "empty and partial braces in an assignment");

    // `Struct.field` reads a member's default where a value is expected.
    default_count: int = Defaulted_Outer.count;
    default_size: s64 = Defaulted_Outer.inner.size;
    default_ratio: float = Defaulted_Outer.inner.ratio;
    default_label: string = Defaulted_Outer.label;
    default_zero: int = Defaulted_Outer.zero;

    assert(default_count == 42 && default_size == 7 && default_ratio == 0.5, "defaults of members and nested members");
    assert(default_label == "hi" && default_zero == 0, "string and zero defaults");

    // Types: a literal with no type takes it from where it is used.
    assert(take(.{ 1, 2 }) == 3 && take({ 3, 4 }) == 7, "an untyped literal as an argument");

    // Constant values: a literal of constants is a compile-time constant.
    assert(ORIGIN.y == 2 && TABLE[1].x == 3 && WORDS[2] == "text/plain", "constant literals");
    #assert ORIGIN.x == 1;
    #run assert(TABLE.count == 2);
    runtime := count + 1;
    v := Vec.{ cast(float) runtime, 0 };

    assert(v.x == 8, "a literal of non-constant values in imperative code");

    // Array literals: untyped, typed, dynamic.
    assert(SMALL_NUMBERS[2] == 3, "an untyped literal initializes a typed constant");
    ints := int.[10, 20, 30];
    bare: [3] int = [4, 5, 6];

    assert(ints.count == 3 && ints[2] == 30 && bare[0] == 4, "array literals");
    computed := int.[count, count + 1];

    assert(computed[0] == 7 && computed[1] == 8, "an array literal of non-constant values in imperative code");
    typelist := string.["a", "b"];

    assert(typelist[1] == "b", "typed array literal");
    moves: [..] string;

    array_add(*moves, "e4");
    array_add(*moves, "e5");
    assert(moves.count == 2 && moves[1] == "e5", "dynamic arrays");
    defer array_reset(*moves);

    // Array literals as elements of struct literals, and the reverse.
    pair := Outer.{ inner = .{ 1, 2 } };

    assert(pair.inner.y == 2, "struct literal in struct literal");
    grid: [2][2] int = .[.[1, 2], .[3, 4]];

    assert(grid[1][0] == 3, "array of arrays");

    // Storage of literals: array literals are writable data.
    w := int.[1, 2, 3];
    w[0] = 9;
    assert(w[0] == 9 && ints[0] == 10, "a literal's elements are a copy that may be written");

    // Member defaults.
    f: Flags;

    assert(f.first_move && !f.quiet && f.count == 4, "member defaults mix true and false");
    assert(Flags != Flags_Other, "different defaults, different types");
    other: Flags_Other;

    assert(!other.first_move, "the other declaration's default");

    // Initialization: memory is zeroed by default, so members without defaults are zero.
    z: Outer;

    assert(z.id == 0 && z.inner.x == 0 && z.name == "", "zero by default");
    z.id = 5;
    z = .{};
    assert(z.id == 0, "a whole struct can be cleared");
    z.id = 6;
    assert(z.id == 6, "and then assigned");

    // `---` leaves a value uninitialized, so no default applies.
    component: [2] float = ---;
    component[0] = 1;
    component[1] = 2;
    assert(component[0] + component[1] == 3, "an uninitialized array is assignable");

    partly: Partly_Uninitialized;

    assert(partly.kept == 12, "a member with a default keeps it beside an uninitialized one");

    // A generated initializer sets the declared defaults, constants included.
    d := New(Vec3);

    assert(d.x == 1 && d.z == 3, "New runs the initializer");
    free(d);

    print("ok\n");
}
