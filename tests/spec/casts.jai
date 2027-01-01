// Checks the rules of docs/spec/types/casts.md.
// jailint: allow-file(bool_comparison) -- this test checks the exact value a cast to bool gives.
#import "Basic";

Mode :: enum u8 {
    IDLE;
    BUSY;
}

takes_mode :: (m: Mode) -> int {
    return cast(int) m;
}

Name :: #type,distinct string;
Label :: #type,isa string;
Triple :: #type,distinct[3] int;

name_length :: (n: Name) -> int {
    return (cast(string) n).count;
}

Vec3 :: struct {
    x, y, z: float;
}

operator + :: (a: Vec3, b: Vec3) -> Vec3 {
    return .{ a.x + b.x, a.y + b.y, a.z + b.z };
}

Place :: #type,isa Vec3;

doubled :: (v: Vec3) -> Vec3 {
    return .{ v.x * 2, v.y * 2, v.z * 2 };
}

Base :: struct {
    id: int;
}

Derived :: struct {
    using #as base: Base;
    extra: int;
}

takes_base :: (b: *Base) -> int {
    return b.id;
}

takes_u32 :: (v: u32) -> u32 {
    return v;
}

takes_float :: (v: float) -> float {
    return v;
}

main :: () {
    // Cast syntax: `cast(T) value`, with the destination type first.
    assert(cast(s64) 3.7 == 3 && cast(float64) 3 == 3.0);
    // The general form names the destination type first and the value second.
    assert(cast(s64, 3.7) == 3 && type_of(cast(u8, 5)) == u8);
    // The cast binds tighter than binary operators.
    lhs_value := 7;
    rhs_value := 2;

    assert(cast(float) lhs_value / cast(float) rhs_value == 3.5);
    assert(cast(u8) lhs_value + 1 == 8 && type_of(cast(u8) lhs_value + 1) == u8);

    // `no_check` leaves out the overflow check; `trunc` keeps the low bits.
    big_value := 300;

    assert(cast,no_check(u8) big_value == 44 && cast,trunc(u8) big_value == 44);

    // Implicit conversions: a literal needs no cast and a smaller integer widens.
    little: u8 = 200;
    wider: s32 = little;
    widest: s64 = wider;

    assert(wider == 200 && widest == 200);
    literal_float: float = 2;

    assert(literal_float == 2 && takes_float(3) == 3);
    count := 3;
    as_float: float = cast(float) count;

    assert(as_float == 3);

    // An integer variable converts to a float beside one in a binary operator, on either side.
    scaled := count * 1.5;

    #assert type_of(scaled) == float;
    assert(scaled == 4.5 && as_float - count == 0);
    assert(1.5 / count == 0.5 && count + 0.5 == 3.5 && count < 3.5);
    as_float += count;

    assert(as_float == 6);

    // `any` stores the value's type and a pointer to it.
    anything: Any = 5;

    assert(anything.type.type == .INTEGER && (cast(*int) anything.value_pointer).* == 5);

    // A pointer to a struct that is used as a base converts to a pointer to the base.
    derived := Derived.{ .{ 9 }, 1 };

    assert(takes_base(*derived) == 9);

    // Numeric casts: a float converts to an integer by rounding toward zero.
    assert(cast(s64) 2.9 == 2 && cast(s64) -2.9 == -2 && cast(s64) 0.9 == 0);

    // Pointer casts: an integer converts to a pointer and an address is reinterpreted as another type.
    word: u64 = 0x0102030405060708;
    as_bytes := cast(*u8) *word;

    assert(as_bytes[0] == 8 || as_bytes[0] == 1);
    stored := 1234;
    as_address := cast(u64) *stored;

    assert((cast(*int) as_address).* == 1234);

    // A cast from a pointer to an array type yields a copy; changing the copy does not change the original.
    ints := int.[1, 2];
    copied := (cast(*[2] int) ints.data).*;
    copied[0] = 50;
    assert(ints[0] == 1 && copied[0] == 50);

    // Conversions to bool.
    one_flag: bool = xx 1;
    zero_flag: bool = xx 0;

    assert(one_flag && !zero_flag && !!7 == true && !!0 == false);
    full := int.[1];
    nothing: [] int;

    assert(cast(bool) full && !cast(bool) nothing);

    // Auto cast: the target type comes from the context and the conversion follows the explicit cast rules.
    small_from_big: s64 = 12;
    narrow: s16 = xx small_from_big;

    assert(narrow == 12);
    as_u32 := takes_u32(xx small_from_big);

    assert(as_u32 == 12);
    to_float: float = xx 3;

    assert(to_float == 3);

    // Folded checks of the earlier casts and conversions suite follow.
    // cast.1: the example's values.
    wide: u16 = 298;
    small := cast,no_check(u8) wide;

    assert(small == 42, "no_check wraps 298 to 42");
    t := cast,trunc(u8) 256;

    assert(t == 0, "trunc of 256 is 0");
    x: u8 = xx,trunc 298;

    assert(x == 42, "xx,trunc takes the declared type");

    // A declaration without a type has nothing to convert to, so it keeps the value's type.
    kept_wide: s32 = 7;
    kept := xx kept_wide;

    #assert type_of(kept) == s32;
    assert(kept == 7, "xx with no target keeps the value");
    p := (42).(u8);

    assert(type_of(p) == u8 && p == 42, "postfix form");
    f: float32 = 3.7;
    bits := cast,force(u32) f;

    assert(bits == 1080872141, "cast,force reinterprets float bits");

    // cast.2: `trunc` and `no_check` keep the low bits of a value that does not fit.
    w := 300;

    assert(cast,trunc(u8) w == 44, "300 to u8 is 44");
    neg := -1;

    assert(cast,no_check(u16) neg == 65535, "-1 to u16");

    // cast.3: float to integer truncates toward zero.
    a := -3.99;

    assert(cast(s64) a == -3, "-3.99 to -3");
    b := 3.99;

    assert(cast(s64) b == 3, "3.99 to 3");

    // cast.4: s8 -1 to u64, unchecked.
    n: s8 = -1;

    assert(cast,no_check(u64) n == 18446744073709551615, "sign extends then reinterprets");

    // cast.5: cast,force between same-size integer and float.
    one_bits: u64 = 0x3ff0_0000_0000_0000;

    assert(cast,force(float64) one_bits == 1.0, "u64 bits to float64");
    one: float64 = 1.0;

    assert(cast,force(u64) one == 0x3ff0_0000_0000_0000, "float64 to u64 bits");
    half: float32 = 0.5;

    assert(cast,force(u32) half == 0x3f00_0000, "float32 to u32 bits");

    // cast.6: cast(bool) of 5 and "".
    five := 5;
    empty := "";

    assert(cast(bool) five, "5 is true");
    assert(!cast(bool) empty, "\"\" is false");
    assert(cast(bool) "x", "non-empty string is true");

    // cast.7, cast.22: number, enum and pointer casts to bool are exactly true or false.
    two := 2;

    assert(cast(bool) two == true, "2 is exactly true");
    assert(!cast(bool) 2 == false, "!cast(bool) 2 is false");
    busy := Mode.BUSY;

    assert(cast(bool) busy == true && cast(bool) Mode.IDLE == false, "enum to bool");
    np: *int = null;

    assert(cast(bool) np == false && cast(bool) *two == true, "pointer to bool");

    // cast.8: *void accepts any pointer, and converts back implicitly.
    value := 77;
    vp: *void = *value;
    ip: *int = vp;

    assert(ip.* == 77, "*void back to *int");
    raw := alloc(size_of(int));
    typed: *int = raw;
    typed.* = 5;
    assert(typed.* == 5, "alloc result as *int");
    free(raw);

    // cast.9: postfix casts take modifiers after the type.
    big: u64 = 0x1_0000_0005;

    assert(big.(u32, trunc) == 5, "postfix trunc");
    assert(big.(u16, no_check) == 5, "postfix no_check");

    // cast.11: in `xx a == b`, a takes b's type.
    err: s32 = 0;

    assert(xx err == false, "xx s32 compared with a bool");
    wide_code: s32 = 0x101;

    assert(xx,trunc wide_code == cast(u8) 1, "xx s32 narrowed to the u8 on the right");
    level: u8 = 1;

    assert(xx level == Mode.BUSY, "xx u8 compared with an enum");

    // cast.13: ifx takes the else-type when only the then-value converts to it.
    some_float: float = 2.5;
    yes := true;
    mixed := ifx yes then 0 else some_float;

    #assert type_of(mixed) == float;
    assert(mixed == 0, "then-value converted to float");
    other: float64 = 4;
    wider_wins := ifx yes then some_float else other;

    #assert type_of(wider_wins) == float64;

    // cast.21: pointer & | ^ integer keep the pointer type.
    words: [4] u64;
    wp := *words[2];

    assert(type_of(wp & 7) == *u64 && type_of(wp | 1) == *u64 && type_of(wp ^ 1) == *u64, "pointer type kept");
    assert(cast(u64) ((wp | 1) ^ 1) == cast(u64) wp, "| then ^ round-trips");
    assert(cast(u64) (wp & 7) == 0, "aligned pointer masks to 0");

    // cast.23: pointers and integers convert both ways.
    addr := cast(s64) wp;
    back := cast(*u64) addr;

    assert(back == wp, "integer back to pointer");
    assert(cast(*u8) 0 == null, "cast(*u8) 0 is null"); // jailint: allow(zero_ptr)

    // cast.25: a string literal converts to *u8.
    lit: *u8 = "abc";

    assert(lit[0] == #char "a" && lit[2] == #char "c", "literal as *u8");

    // cast.26: literals convert to distinct / isa string variants, and .[...] to a distinct array.
    nm: Name = "hello";

    assert(name_length("hello") == 5, "literal as a distinct string argument");
    assert((cast(string) nm).count == 5, "distinct string variable");
    lb: Label = "tag";
    s: string = lb;

    assert(s == "tag", "isa variant converts to its base");
    tr: Triple = .[1, 2, 3];

    assert((cast([3] int) tr)[2] == 3, "array literal as a distinct array");

    // cast.27, cast.28: a call on an isa variant whose result is the base type returns the variant.
    pa: Place = .{ 1, 2, 3 };
    pb: Place = .{ 1, 1, 1 };
    sum := pa + pb;

    assert(type_of(sum) == Place, "operator + on Place stays Place");
    assert(sum.z == 4, "sum value");
    twice := doubled(pa);

    assert(type_of(twice) == Place && twice.y == 4, "procedure result stays Place");
}
