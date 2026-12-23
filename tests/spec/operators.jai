// Conformance checks for docs/spec/expressions/operators.md. Operands are runtime variables where the
// parser's grouping, not constant folding, decides the result.
// jailint: allow-file(bitwise_precedence, identical_operands) -- this test pins down how Jai groups operators.
#import "Basic";

Quantity :: struct(Unit: Type) {
    value: float;
}

Meters :: struct {}
Seconds :: struct {}

operator + :: (a: $Q/Quantity, b: Q) -> Q {
    return .{ a.value + b.value };
}

Point :: struct {
    x: int;
    inner: *Point;
}

V2 :: struct {
    x, y: float;
}

operator * :: (a: V2, b: V2) -> V2 {
    return .{ a.x * b.x, a.y * b.y };
}

operator * :: (a: V2, k: float) -> V2 {
    return .{ a.x * k, a.y * k };
}

// `+` as `operator +` with `#symmetric` accepts its operands in either order.
Money :: struct {
    cents: int;
}

operator + :: (a: Money, n: int) -> Money #symmetric {
    return .{ a.cents + n };
}

// `||=` and `&&` use short-circuit evaluation.
evaluations := 0;

touch :: (v: bool) -> bool {
    evaluations += 1;
    return v;
}

Bar :: struct {
    #as using base: Point;
    extra: int;
}

Color :: enum {
    RED;
    GREEN;
    BLUE;
}

main :: () {
    one, two, three, four, eight, ten := 1, 2, 3, 4, 8, 10;

    // Operand checks: the literal is checked against the other operand's type, and mixed sizes widen.
    mask: u8 = 0;
    mask = 1;
    small: u8 = 200;
    wide: s64 = 3;

    #assert type_of(small / wide) == s64;
    assert(small / wide == 66, "u8 / s64 divides as s64");
    assert(mask + 254 == 255, "literal checked against u8");

    // Operator overloading: the unit comes from the operand types; `#symmetric` accepts either order.
    d1 := Quantity(Meters).{ 3 };
    d2 := Quantity(Meters).{ 4 };

    #assert type_of(d1 + d2) == Quantity(Meters);
    assert((d1 + d2).value == 7, "operator on a polymorphic struct");
    m := Money.{ 5 };

    assert((m + 3).cents == 8 && (3 + m).cents == 8, "#symmetric");
    a2 := V2.{ 1, 2 };

    assert((a2 * 2).y == 4 && (a2 * a2).y == 4, "operators resolve by operand types");
    // not yet: named infix operators. The lexer rejects the single tick, so the check stays a comment.
    //     assert(a2 'dot' a2 == 5, "named infix operator");

    // Assignment operators: without `operator *=`, `a *= b` is `a = a * b`.
    a2 *= 3;
    assert(a2.x == 3 && a2.y == 6, "compound assignment falls back to the operator");

    // `||=` evaluates its right side only when the left side needs it.
    flag := true;

    evaluations = 0;
    flag ||= touch(false);
    assert(evaluations == 0, "||= short circuits");
    flag = false;
    flag ||= touch(true);
    assert(flag && evaluations == 1, "||= evaluates when needed");
    flag &&= touch(false);
    assert(!flag && evaluations == 2, "&&= evaluates when the left is true");

    // Arithmetic is unchecked by default: overflow wraps.
    wrap: u8 = 255;

    wrap += 1;
    assert(wrap == 0, "unchecked unsigned overflow wraps");

    // Addition, concatenation and increment: numbers add; there is no ++ or --.
    n := 5;

    n += 1;
    assert(n == 6, "numbers add");

    // Equality on strings compares contents; bool operators are short-circuit.
    s1 := "ab";
    s2 := join_two("a", "b");

    assert(s1 == s2, "strings compare by content");
    evaluations = 0;
    result := false && touch(true);
    result2 := true || touch(true);

    assert(!result && result2 && evaluations == 0, "&& and || short circuit");

    // Rotations: the amount may exceed the word size.
    r: u8 = 0x81;

    assert(r <<< 1 == 0x03, "rotate left");
    assert(r >>> 1 == 0xC0, "rotate right");
    assert(r <<< 9 == 0x03, "rotate by more than the width");

    // Constant expressions are evaluated at compile time.
    #assert 2 + 3 * 4 == 14;
    #assert (1 << 4) - 1 == 15;
    CONSTANT :: 6 * 7;

    #assert CONSTANT == 42;

    // Addresses and pointers: unary `*` takes an address and also applies to types; `.*` dereferences.
    p := Point.{ x = 5 };
    pp := *p;

    #assert type_of(pp) == *Point;
    #assert type_of(*int) == Type;
    // jailint: allow(redundant_deref)
    assert(pp.*.x == 5 && pp.x == 5, "postfix .* and the dot reach members through a pointer");
    px := *p.x;
    px.* = 9;
    assert(p.x == 9, "address of a field");

    // The superseded `<<p` still reads through a pointer but is deprecated in favour of `p.*`.
    assert(<<px == 9, "the old dereference form warns and still works");

    // `!` tests a number or a pointer directly.
    zero := 0;
    nothing: *int;

    assert(!zero && !nothing && !!px && !!one, "! on numbers and pointers");

    // Pointer arithmetic.
    values := int.[10, 20, 30, 40];
    cursor := *values[0];

    cursor += 2;
    assert(cursor.* == 30 && (cursor - 1).* == 20 && (cursor + 1).* == 40, "adding and subtracting a count");
    assert(cursor - *values[0] == 2, "pointer difference counts elements");

    // A pointer to a struct converts to a pointer to its `#as` base.
    bar := Bar.{ extra = 1 };
    base: *Point = *bar;

    assert(base == cast(*Point) *bar, "derived pointer converts to the base");

    // Member access and subscripts: enum values index arrays.
    named: [Color.BLUE + 1] int;

    named[Color.GREEN] = 7;
    assert(named[1] == 7, "enum value as an index");

    // Comma operator: each target may be any expression, and the right side is evaluated first.
    swap_a, swap_b := 1, 2;

    swap_a, swap_b = swap_b, swap_a;
    assert(swap_a == 2 && swap_b == 1, "multiple assignment swaps");
    arr: [2] int;

    arr[0], arr[1] = 3, 4;
    assert(arr[0] == 3 && arr[1] == 4, "array elements as targets");

    // Precedence and associativity: every binary level is left associative.
    assert(eight / two / two == 2, "8 / 2 / 2");
    assert(one << one << two == 8, "1 << 1 << 2");
    assert(ten - four - three == 3, "10 - 4 - 3");
    assert(ten % four % three == 2, "10 mod 4 mod 3");

    // Postfix binds before prefix.
    q := Point.{ x = 7, inner = *p };
    ptr := *q.inner;
    arr2 := int.[3, 4];

    #assert type_of(ptr) == **Point;
    assert(-p.x == -9, "-p.x is -(p.x)");
    assert(-arr2[1] == -4, "-a[i] is -(a[i])");

    // Prefix binds before the bitwise level.
    bits := 0b1100;

    assert(~bits & 0xF == 0b0011, "~a & b is (~a) & b");
    assert(-two & 0xFF == 0xFE, "-a & b is (-a) & b");

    // & | ^ << >> share one level, left to right.
    assert(one | two & four == 0, "1 | 2 & 4 is (1 | 2) & 4");
    assert(four & two | one == 1, "4 & 2 | 1");
    assert(one ^ three & two == 2, "1 ^ 3 & 2 is (1 ^ 3) & 2");

    // A prefix cast takes the bitwise level into its operand: it binds more loosely than shift and &.
    b: u8 = 0x12;

    assert(cast(u32) b << 4 | 1 == 0x21, "cast(u32) b << 4 | 1 is cast(u32) ((b << 4) | 1)");
    hex: u32 = 0x7F3C00;
    red := cast(float) (hex >> 16) & 0xFF;

    #assert type_of(red) == float;
    assert(red == 127, "the mask applies before the cast");

    // Bitwise binds before multiplicative; % is below * and / and above + and -.
    assert(one << two * three == 12, "1 << 2 * 3 is (1 << 2) * 3");
    assert(ten * one >> one == 0, "10 * 1 >> 1 is 10 * (1 >> 1)");
    assert(ten % three * two == 4, "10 mod 3 * 2 is 10 mod (3 * 2)");
    assert(ten * three % four == 2, "10 * 3 mod 4 is (10 * 3) mod 4");
    tab, col := 4, 6;

    assert(tab - col % tab == 2 && col % tab + one == 3, "mod binds above + and -");

    // Additive binds before relational, relational before equality, equality before &&, && before ||.
    assert(one + two < four && !(one + three < four), "1 + 2 < 4");
    assert(one < two == three < four, "a < b == c < d");
    x0f, x33 := 0x0F, 0x33;

    assert(x0f & x33 == 0x03, "bitwise binds before equality");
    t, f := true, false;

    assert(one == one && t && !(one == two && t), "equality binds before &&");
    assert(t || f && f && !(f && t || f), "&& binds before ||");

    // Parentheses override the order, and are not needed around every subexpression.
    assert((one + two) * three == 9 && one + two * three == 7, "parentheses");
    words: [4] u32;
    p0 := *words[0];
    p2 := *words[2];
    diff := cast(s64) p2 - cast(s64) p0;

    #assert type_of(diff) == s64;
    assert(diff == 8, "cast(s64) p - cast(s64) q subtracts two integers");

    // The dot operator binds tighter than everything else: member access first.
    assert(q.inner.x * 2 == 18, "x.y binds first");

    print("ok\n");
}

join_two :: (a: string, b: string) -> string {
    return tprint("%1%2", a, b);
}
