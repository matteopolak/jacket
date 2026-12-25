// Conformance for docs/spec/types/types.md.
#import "Basic";

// Type definitions: a name for a type, a struct, procedure types with `#type`.
Pid :: u32;

Lily :: struct {
    id: int;
}

Lily_Move_Info :: struct {
    lily: *Lily;
    target_position: Vector3;
}

Vector3 :: struct {
    x, y, z: float;
}

Callback :: #type (int) -> bool;

Foo :: int;

// Distinct types and `isa`.
Handle :: #type,distinct u32;
Filename :: #type,isa string;
Fully_Pathed :: #type,isa Filename;

// Types that convert to a base type through `using #as`.
Position3 :: struct {
    using #as v: Vector3;
}

Velocity3 :: struct {
    using #as v: Vector3;
}

take_vector :: (v: Vector3) -> float {
    return v.x + v.y + v.z;
}

take_name :: (name: Filename) -> int {
    return cast(int) name.count;
}

take_string :: (s: string) -> int {
    return cast(int) s.count;
}

which :: (x: float32) -> int {
    return 32;
}

which :: (x: float64) -> int {
    return 64;
}

// A type passed by value, an anonymous struct type among them.
size_of_type :: (t: Type) -> s64 {
    return (cast(*Type_Info) t).runtime_size;
}

// A parameter of type Any does not make the procedure polymorphic.
is_int :: (value: Any) -> bool {
    return value.type == type_info(int);
}

// A type computed during compilation.
pick_type :: (wide: bool) -> Type {
    return ifx wide then s64 else s16;
}

Computed :: #run pick_type(false);

// An `Any` made from a variable points at it, whatever the arguments after it do.
store :: (any: Any, n: int) {
    (cast(*int) any.value_pointer).* = n;
}

seven :: () -> int {
    return 7;
}

any_of_variables :: () {
    written: int;
    items: [2] int;

    store(written, seven());
    store(items[1], seven());

    assert(written == 7 && items[1] == 7);
}

main :: () {
    any_of_variables();
    // An integer variable combined with a float is converted to the float type.
    whole := 1;
    part := 2.5;

    assert(whole + part == 3.5 && whole < part);

    float_default();
    // Static typing: every constant, variable and expression has a type.
    x := 5;
    s := "str";

    #assert type_of(x) == s64 && type_of(s) == string && type_of(x + 1) == s64 && type_of(x < 2) == bool;

    // Types as values: a type has the type `type`, including `type` itself.
    t: Type = s32;

    #assert type_of(t) == Type && type_of(Type) == Type && type_of(s32) == Type;
    types := Type.[s8, u16, float64];

    assert(types.count == 3 && types[1] == u16, "arrays may contain types");
    assert((cast(*Type_Info) types[0]).runtime_size == 1, "an array element that is a type");
    assert(tprint("%", t) == "s32", "a type value prints as its name");

    anonymous: struct {
        a: s32;
        b: s32;
    };

    held := type_of(anonymous);

    assert(size_of_type(type_of(anonymous)) == 8 && size_of_type(s16) == 2, "a type, an anonymous struct type included, is passed by value");
    assert(held != Type && (cast(*Type_Info) held).runtime_size == 8, "an anonymous struct type is a value");

    // Types at run time: no new types come into being, and values compare.
    assert(type_info(held) != null && t == s32 && t != s64, "types are available at run time");

    // Literals have default types, and a literal that is not constant is allowed in imperative scope.
    n := 5;

    #assert type_of(n) == s64;
    c := #char "x";

    #assert type_of(c) == u8;

    // Type definitions.
    pid: Pid = 4;

    #assert type_of(pid) == u32;
    info := Lily_Move_Info.{ target_position = .{ 1, 2, 3 } };

    assert(info.lily == null && info.target_position.y == 2, "a struct type definition");

    cb: Callback = (a: int) -> bool {
        return a > 0;
    };

    assert(cb(1) && !cb(0), "a procedure type with #type");

    // Declarations: the type position takes a constant type; computed types work too.
    from_instance := info;

    #assert type_of(from_instance) == Lily_Move_Info;
    computed: Computed = 7;

    #assert type_of(computed) == s16;
    local_type :: #run pick_type(true);
    wide_var: local_type = 1;

    #assert type_of(wide_var) == s64;

    // Type identity: types are compared by what they are, not by the names attached to them.
    foo: Foo = 3;

    #assert Foo == int && Foo == s64 && type_of(foo) == s64;
    assert(Foo == int && Pid == u32, "an alias is the same type");
    #assert [4] int == [4] s64 && *Lily == *Lily && (#type (int) -> bool) == Callback;

    // Distinct types: literals convert; values do not, so a cast is needed.
    a: Handle = 5;
    b: u32 = 6;

    a = cast(Handle) b;
    assert(cast(u32) a == 6, "an explicit cast to and from a distinct type");
    a = a + 1;
    assert(cast(u32) a == 7, "math operators take integer literals beside a distinct integer");
    #assert Handle != u32;
    assert(size_of(Handle) == 4, "same size as the base");

    // Implicit conversions.
    pos := Position3.{ .{ 1, 2, 3 } };
    vel := Velocity3.{ .{ 4, 5, 6 } };

    assert(take_vector(pos) == 6 && take_vector(vel) == 15, "both convert implicitly to the base");
    name := cast(Filename) "*/cake";

    assert(take_string(name) == 6, "a Filename may be used where a string is expected");
    full := cast(Fully_Pathed) name;

    assert(take_name(full) == 6, "an isa type converts to its base");

    // Integers: operands of different integer types combine, widening automatically.
    byte: u8 = 200;
    half: u16 = byte;
    word: u32 = half;
    signed_wide: s32 = byte;
    tiny: s8 = -5;
    wide_signed: s64 = tiny;

    assert(half == 200 && word == 200 && signed_wide == 200 && wide_signed == -5, "widening keeps the value");
    mixed := byte + half;

    #assert type_of(mixed) == u16;

    // Integer division truncates; unsigned values are never negative.
    m7 := -7;
    two := 2;

    assert(m7 / two == -3 && m7 % 3 == -1 && 7 / -two == -3 && 7 % -3 == 1, "division truncates toward zero");
    u: u32 = 0;

    assert(u >= 0 && !(u < 0), "an unsigned value is never below zero");

    // Wrapping at the declared width.
    v: u8 = 255;
    v += 1;
    assert(v == 0, "u8 wraps to 0");
    w: s8 = 127;
    w += 1;
    assert(w == -128, "s8 wraps to -128");
    top: u64 = 18446744073709551615;

    assert(top + 1 == 0 && top == 0xFFFF_FFFF_FFFF_FFFF, "u64 wraps");
    bottom: s64 = -9223372036854775808;

    assert(bottom < 0 && bottom - 1 > 0, "s64 wraps");
    assert(1_000 == 1000 && 0xFF_FF == 65535 && 0b1010 == 10, "literal forms");

    // Floating-point numbers: no suffix; infinities from division by zero.
    zero := 0.0;
    pos_inf := 1.0 / zero;
    neg_inf := -1.0 / zero;

    assert(pos_inf > 1.0e38 && pos_inf == pos_inf * 2 && neg_inf < -1.0e38, "float division by zero");
    f32: float32 = 1.25;
    f64: float64 = f32;

    assert(f64 == 1.25, "float32 widens to float64");
    assert(which(f32) == 32 && which(f64) == 64, "overloads by float width");

    // Booleans.
    yes := true;
    no := false;

    assert((yes && yes) && !(yes && no) && (yes || no) && !(no || no), "and, or");
    assert(!no && !!yes && (!yes) == no, "negation flips");

    // any: stores a value of any type with its type information.
    a1: Any = 5;
    a2: Any = "text";

    assert(a1.type == type_info(int) && a2.type == type_info(string), "type information in any.type");
    assert((cast(*int) a1.value_pointer).* == 5 && (cast(*string) a2.value_pointer).* == "text", "the address of the value in value_pointer");
    assert(size_of(Any) == 16, "two pointers");
    #assert type_of(a1.type) == *Type_Info && type_of(a1.value_pointer) == *void;
    as_proc: (Any) -> bool = is_int;

    assert(as_proc(3) && !as_proc("s") && as_proc(a1), "an Any parameter keeps one procedure, not one per type");
    from_float: Any = 2.5;

    assert(from_float.type.type == .FLOAT, "any holds floats too");

    // size_of takes a type.
    assert(size_of(s64) == 8 && size_of(Vector3) == 12 && size_of([3] s16) == 6, "size of a type");

    print("ok\n");
}

// Untyped float constants default to float64; a variable declared from one is float32.
#if true {
    float_default :: () {
        #assert type_of(1.5) == float64;
        value := 2.5;

        #assert type_of(value) == float32;
        SHORT :: 0.1;

        assert(SHORT == 0.1, "the constant keeps float64 precision");
    }
}
