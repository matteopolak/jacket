// Checks the rules of docs/spec/procedures/arguments.md.
#import "Basic";

Viewpoint :: struct {
    zoom: float;
}

Probe :: #import "Param_Probe";
Toned :: #import "Param_Probe"(TONE = 1);
Loud :: #import "Param_Probe"(LOUD = true, COUNT = 2);
Loud_Again :: #import "Param_Probe"(LOUD = true, COUNT = 2);
Traced :: #import "Param_Probe"()(TRACE = true);
Fancy :: #import "Param_Probe"(STYLE = .FANCY, TAG = Color.GREEN);
Paired :: #import "Param_Probe"(TAG = Pair.{ 3, 4 });
Wide :: #import "Param_Probe"(WIDTH = 2);
Narrow :: #import "Param_Probe"(WIDTH = cast(u8) 9);

Color :: enum {
    RED;
    GREEN;
}

Pair :: struct {
    a: s32;
    b: s32;
}

// Declaring parameters: a pointer parameter and a float parameter.
scale :: (vp: *Viewpoint, dt: float) {
    vp.zoom *= dt;
}

// A `$` before a type makes the parameter polymorphic.
poly_size :: (v: $T) -> int {
    return size_of(T);
}

// An array view parameter takes a fixed-size and a dynamic array.
total :: (items: [] int) -> int {
    t := 0;
    for items t += it;
    return t;
}

// A procedure can be an argument to another procedure.
apply :: (proc: (int) -> int) -> int {
    return proc(5);
}

increment :: (arg: int) -> int {
    return arg + 1;
}

// Compile-time parameters: a Boolean fixes each instance, and a type parameter is a value.
sin_or_neg :: (x: float64, $NEGATE: bool) -> float64 {
    #if NEGATE return -x;
    else return x;
}

default_of :: ($T: Type) -> T {
    value: T;
    return value;
}

// Out parameters: several results.
two_results :: () -> int, string {
    return 2, "two";
}

// Implicit context: a callee sees and changes the context its caller holds.
bump_level :: () {
    context.log_level = .VERY_VERBOSE;
}

// Struct parameters are constants resolved during compilation and may have defaults.
Buffer :: struct($N: int, $Fill := 7) {
    data: [N] u8;
    fill :: Fill;
}

// Passing arguments: a large struct argument is a copy; the callee cannot change the caller's value.
Big :: struct {
    a, b, c, d: int;
}

change_copy :: (original: Big) -> int {
    b := original;
    b.a = 99;
    return b.a + b.d;
}

Foo :: enum {
    A;
    B;
}

// Implicit context: a call's `,,` modifier replaces part of the context for that call only.
counting_allocator_proc :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    if mode == .ALLOCATE {
        counter := cast(*int) data;
        counter.* += 1;
    }

    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

make_big :: () -> *Big {
    return New(Big);
}

pick :: (foo: Foo) -> int {
    return cast(int) foo;
}

named_sum :: (first: int, second: int, third := 10) -> int {
    return first * 100 + second * 10 + third;
}

describe :: (args: ..Any) -> int {
    n := 0;
    for args if it.type != null n += 1;
    return n;
}

as_u16 :: (x: u16) -> u16 {
    return x;
}

// An import gives an enum parameter what a declaration of the enum accepts.
enum_parameter_from_a_number :: () {
    assert(Toned.tone_is_fancy() && !Probe.tone_is_fancy());
}

main :: () {
    enum_parameter_from_a_number();
    // Declaring parameters: a pointer parameter and a float parameter.
    vp := Viewpoint.{ 4 };

    scale(*vp, 0.5);
    assert(vp.zoom == 2);

    // `$` before a parameter's type makes the procedure polymorphic.
    assert(poly_size(cast(u16) 1) == 2 && poly_size("") == 16);

    {
        assert(poly_size(1.0) == 4);
    }

    // An array view parameter accepts fixed and dynamic arrays.
    fixed := int.[1, 2, 3];
    dynamic: [..] int;

    array_add(*dynamic, 10);
    array_add(*dynamic, 20);
    assert(total(fixed) == 6 && total(dynamic) == 30);

    // A procedure passed as an argument.
    assert(apply(increment) == 6);

    // Compile-time parameters fix an instance and let the compiler compile out code.
    assert(sin_or_neg(2, true) == -2 && sin_or_neg(2, false) == 2);

    // A type parameter receives a type value and the body can declare variables of it.
    assert(default_of(int) == 0 && default_of(float) == 0 && default_of(string) == "");
    assert(type_of(default_of(u8)) == u8);

    // A procedure can have several out parameters.
    n, name := two_results();

    assert(n == 2 && name == "two");
    info := cast(*Type_Info_Procedure) type_of(two_results);

    assert(info.return_types.count == 2 && info.argument_types.count == 0);

    // Implicit context: a callee's change to the context is seen by the caller.
    previous := context.log_level;

    bump_level();
    assert(context.log_level == .VERY_VERBOSE);
    context.log_level = previous;

    // A `,, allocator = ...` after the arguments makes this call allocate through that allocator.
    allocation_count := 0;
    counted := Allocator.{ counting_allocator_proc, *allocation_count };
    through := make_big(,, allocator = counted);

    assert(allocation_count == 1);

    plain := make_big();

    assert(allocation_count == 1);
    free(through,, allocator = context.default_allocator);
    free(plain);

    // Struct parameters: values are constants and defaults apply when omitted.
    small: Buffer(4);
    full: Buffer(4, 1);

    assert(small.data.count == 4 && small.fill == 7 && full.fill == 1);
    assert(size_of(Buffer(9)) == 9);

    // Struct arguments can be given by name.
    named: Buffer(Fill = 3, N = 5);

    assert(named.data.count == 5 && named.fill == 3);

    // Passing arguments: a large struct is passed as a copy.
    big := Big.{ 1, 2, 3, 4 };

    assert(change_copy(big) == 103 && big.a == 1);

    // Argument matching: named arguments in any order and an inferred enum member.
    assert(named_sum(second = 2, first = 1) == 130);
    assert(named_sum(1, 2, third = 3) == 123);
    assert(pick(.B) == 1);

    // No implicit conversion between integers and floats of a polymorphic call.
    assert(poly_size(1) == 8 && poly_size(cast(float32) 1) == 4);

    // Variable arguments: each argument is put in an `any`.
    assert(describe(1, "a", 2.5, Foo.A) == 4);

    // Module parameters: values are fixed per instance.
    assert(Loud.greeting("bob") == "HELLO bob;HELLO bob;");
    assert(Probe.greeting("bob") == "hello bob;");
    assert(Probe.bump() == 1 && Loud.bump() == 1 && Probe.bump() == 2);

    // Imports with equal arguments are one instance.
    assert(Loud_Again.bump() == 2);

    // Program parameters: set once, shared by every instance and read from loaded files.
    assert(Probe.trace_enabled() && Traced.trace_enabled());
    assert(Loud.trace_enabled() && Fancy.trace_enabled());
    assert(Traced.bump() == 3);

    // A module parameter takes its declared type, enum or struct value, or stays an untyped number.
    assert(Loud.count_type() == s64 && Loud.COUNT == 2);
    assert(Fancy.style_is_fancy() && !Probe.style_is_fancy());
    assert(Fancy.tag_type() == Color && Fancy.TAG == .GREEN);
    assert(Paired.tag_type() == Pair && Paired.TAG.b == 4);
    assert(as_u16(Wide.WIDTH) == 2);
    small_width: u8 = Wide.WIDTH;
    half_width: float32 = Wide.WIDTH;

    assert(small_width == 2 && half_width == 2);
    assert(type_of(Narrow.WIDTH) == u8 && Narrow.WIDTH == 9);

    // Parameters are constants in the module's loaded files, and a default can come from the trailing block.
    assert(Wide.width() == 2 && Narrow.width() == 9);
    assert(Probe.width() == 40 && Probe.WIDTH == 40);
}
