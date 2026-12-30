// Conformance checks for docs/spec/expressions/operator-overloading.md.
#import "Basic";
#import "Bit_Array";

V2 :: struct {
    x, y: float;
}

operator + :: (a: V2, b: V2) -> V2 {
    return .{ a.x + b.x, a.y + b.y };
}

operator == :: (a: V2, b: V2) -> bool {
    return a.x == b.x && a.y == b.y;
}

operator [] :: (v: V2, i: int) -> float {
    if i == 0 return v.x;
    return v.y;
}

operator - :: (a: V2) -> V2 {
    return .{ -a.x, -a.y };
}

operator * :: (a: V2, k: float) -> V2 {
    return .{ a.x * k, a.y * k };
}

operator * :: (a: V2, b: V2) -> float {
    return a.x * b.x + a.y * b.y;
}

Slots :: struct {
    cells: [3] int;
}

operator *[] :: (s: *Slots, i: int) -> *int {
    return *s.cells[i];
}

Doubler :: struct {
    stored: [4] int;
}

operator [] :: (d: Doubler, i: int) -> int {
    return d.stored[i];
}

operator []= :: (d: *Doubler, i: int, value: int) {
    d.stored[i] = value * 2;
}

Perm :: enum_flags u16 {
    READ :: 1;
    WRITE :: 2;
    EXEC :: 4;
}

// A name that begins with the word is an ordinary procedure, whatever it takes.
operator_count :: (a: int) -> int {
    return a;
}

// A `+` on two types that both convert to a base resolves to the base's operator.
Vector3 :: struct {
    x, y, z: float;
}

Position3 :: struct {
    #as using v: Vector3;
}

Velocity3 :: struct {
    #as using v: Vector3;
}

operator + :: (a: Vector3, b: Vector3) -> Vector3 {
    return .{ a.x + b.x, a.y + b.y, a.z + b.z };
}

// Overload selection: `+=` uses `operator +=` when one fits and falls back to `operator +`.
Acc :: struct {
    n: int;
}

operator + :: (a: Acc, b: Acc) -> Acc {
    return .{ a.n + b.n };
}

operator += :: (a: *Acc, k: int) {
    a.n += k * 10;
}

accs: [2] Acc;
acc_reads: int;

acc_at :: (i: int) -> *Acc {
    acc_reads += 1;
    return *accs[i];
}

// Evaluation: an overload is called like a procedure, so a polymorphic one matches as one.
Box :: struct(T: Type) {
    v: T;
}

operator + :: (a: Box($T), b: Box(T)) -> Box(T) {
    return .{ a.v + b.v };
}

main :: () {
    a := V2.{ 1, 2 };
    b := V2.{ 3, 4 };

    // opov.3: operator + on a struct.
    c := a + b;

    assert(c.x == 4 && c.y == 6, "V2 + V2");
    // opov.4: operator == on a struct.
    assert(!(a == b), "different V2 values are not ==");
    assert(c == V2.{ 4, 6 }, "equal V2 values are ==");
    // opov.5: operator [] on a struct value.
    assert(a[1] == 2 && a[0] == 1, "V2 indexing");

    // opov.1: binary and unary operators go through overload resolution by operand types.
    n := -a;

    assert(n.x == -1 && n.y == -2, "unary operator -");
    scaled := a * 2.0;

    assert(scaled.x == 2 && scaled.y == 4, "V2 * float picks the scalar overload");
    assert(a * b == 11.0, "V2 * V2 picks the dot overload");

    // opov.6: != falls back to !(==).
    assert(a != b, "!= from ==");
    assert(!(c != V2.{ 4, 6 }), "!= from == on equal values");

    // opov.7: x[i] with only operator *[] reads through the returned pointer. (Assigning
    // through it, opov.8, is pinned by index-operator-fallback.jai, which has no []= in scope.)
    s: Slots;
    s.cells[1] = 9;
    assert(s[1] == 9, "operator *[] dereferenced for reads");

    // opov.9: operator []= handles indexed assignment.
    d: Doubler;
    d[1] = 5;
    assert(d[1] == 10, "operator []= stores through the overload");

    // opov.2: a module's operator overloads apply where its type is used.
    bits: Bit_Array;

    init_bit_array(*bits, 16);
    bits[5] = true;
    assert(bits[5] && !bits[4], "Bit_Array's operator [] and []= are visible here");
    deinit(*bits);

    // opov.10: & | ~ on enum_flags keep the enum type.
    f: Perm = .READ;
    f |= .WRITE;
    both := f & .WRITE;

    #assert type_of(both) == Perm;
    #assert type_of(f | .EXEC) == Perm;
    #assert type_of(~f) == Perm;
    assert((f & ~ .READ) == .WRITE, "masking a flag out");
    // opov.11: a flag test compares with a literal zero.
    assert(f & .WRITE != 0, "set flag is nonzero");
    assert(f & .EXEC == 0, "unset flag is zero");

    // Overloadable operators: overloading does not alter parsing, so precedence is unchanged.
    mixed := a + b * 2.0;

    assert(mixed.x == 7 && mixed.y == 10, "`*` still binds tighter than `+` with overloads");

    // Operand types: only struct operands consult the overloads.
    ia, ib := 2, 3;

    assert(ia + ib == 5, "int + int is the built-in one");
    assert(operator_count(3) == 3, "`operator_count` is not an operator");
    pos := Position3.{ .{ 1, 2, 3 } };
    vel := Velocity3.{ .{ 10, 20, 30 } };
    moved := pos + vel;

    #assert type_of(moved) == Vector3;
    assert(moved.x == 11 && moved.z == 33, "unrelated types with a common base use the base's operator");

    // Overload selection.
    acc := Acc.{ 1 };

    acc += 2;
    assert(acc.n == 21, "operator += takes the compound assignment");
    acc += Acc.{ 4 };
    assert(acc.n == 25, "operator + serves when no operator += fits");

    acc_at(1).* += 3;
    assert(accs[1].n == 30 && acc_reads == 1, "an operator compound assignment evaluates its target once");

    // Evaluation.
    bsum := Box(int).{ 2 } + Box(int).{ 5 };
    fsum := Box(float).{ 1.5 } + Box(float).{ 1.5 };

    assert(bsum.v == 7 && fsum.v == 3, "polymorphic operator matches like a procedure");

    // not yet: overloading `&&` and `||` for a struct is not supported, so no short-circuit check.

    print("ok\n");
}
