// Ours: each of these once ran and gave another result than the program says.
#import "Basic";

pick :: (x: float) -> string {
    return "float";
}

pick :: (x: int) -> string {
    return "int";
}

picked :: #procedure_of_call pick(1);

total :: (xs: ..int) -> int {
    t := xs.count * 100;
    for xs t += it;
    return t;
}

total34 :: #bake_arguments total(xs = .[3, 4]);

calls := 0;

tick :: () -> int {
    calls += 1;
    return calls;
}

Point :: struct {
    x: int;
}

order :: (p: Point, b: int) -> int {
    return p.x * 10 + b;
}

spread :: (p: Point, rest: ..int) -> int {
    return p.x * 100 + rest[0] * 10 + rest[1];
}

Held :: struct {
    a: int;
}

Holder :: struct {
    using held: *Held;
    other: int;
}

renaming :: (names: [] string) {
    for *names if it.* == "a" it.* = "renamed";
}

Meters :: struct {
    x: int;
}

Height :: #type,isa Meters;

flatten :: (h: Height) -> Meters {
    return .{ h.x };
}

kind :: (m: Meters) -> string {
    return "base";
}

kind :: (h: Height) -> string {
    return "variant";
}

named := "global";
seen := "";

deferred_name :: (early: bool) {
    defer seen = named;
    if early return;
    named := "local";
    named = "written";
}

Cell :: struct {
    x: int;
}

cells: [2] Cell;

operator + :: (a: Cell, b: Cell) -> Cell {
    cells[0].x = 99;
    cells[1].x = 99;
    return .{ a.x + b.x };
}

Shared :: struct {
    third: *int;
    view: [] int;
    first: *int;
    end: *int;
    slice: string;
    whole: string;
}

shared :: () -> Shared {
    data := NewArray(4, int);
    for *data it.* = it_index + 1;

    text := copy_string("hello world");
    r: Shared;
    r.third = *data[2];
    r.view = data;
    r.first = data.data;
    r.end = data.data + data.count;
    r.whole = text;
    r.slice = .{ 5, text.data + 6 };

    return r;
}

SHARED :: #run shared();

Sized :: struct {
    x: int;
}

operator == :: (a: Sized, b: int) -> bool #symmetric {
    return a.x == b;
}

both :: (n: int) -> int #expand {
    other: int;
    n, other = 10, 20;
    return n + other;
}

typed :: (x: $T) -> Type {
    return type_of(x);
}

Entity :: struct {
    kind: int;
}

Player :: struct {
    using #as base: Entity;
    hp: int;
}

Kept :: struct {
    entity: *Entity;
    text: *u8;
    end: *int;
}

kept :: () -> Kept {
    r: Kept;
    player := New(Player);
    player.kind = 1;
    player.hp = 9;
    r.entity = player;
    r.text = to_c_string("a string that is longer than a cache line of sixty four bytes, to be aligned up");
    numbers := NewArray(4, int);
    for *numbers it.* = it_index + 1;

    r.end = numbers.data + numbers.count;

    return r;
}

KEPT :: #run kept();
NAME :: #run to_c_string("hello");

unwritten :: () -> *u8 {
    first := alloc(256);
    memset(first, 0xAB, 256);
    free(first);
    return alloc(256);
}

UNWRITTEN :: #run unwritten();

placed :: ($T: Type, p: Point, mark: int, q: Point) -> int {
    return p.x * 100 + mark * 10 + q.x;
}

S0 :: struct {}

chosen :: (s: S0) -> int {
    return 0;
}

S1 :: struct {}

chosen :: (s: S1) -> int {
    return 1;
}

S2 :: struct {}

chosen :: (s: S2) -> int {
    return 2;
}

S3 :: struct {}

chosen :: (s: S3) -> int {
    return 3;
}

S4 :: struct {}

chosen :: (s: S4) -> int {
    return 4;
}

S5 :: struct {}

chosen :: (s: S5) -> int {
    return 5;
}

S6 :: struct {}

chosen :: (s: S6) -> int {
    return 6;
}

S7 :: struct {}

chosen :: (s: S7) -> int {
    return 7;
}

S8 :: struct {}

chosen :: (s: S8) -> int {
    return 8;
}

S9 :: struct {}

chosen :: (s: S9) -> int {
    return 9;
}

S10 :: struct {}

chosen :: (s: S10) -> int {
    return 10;
}

S11 :: struct {}

chosen :: (s: S11) -> int {
    return 11;
}

S12 :: struct {}

chosen :: (s: S12) -> int {
    return 12;
}

S13 :: struct {}

chosen :: (s: S13) -> int {
    return 13;
}

S14 :: struct {}

chosen :: (s: S14) -> int {
    return 14;
}

S15 :: struct {}

chosen :: (s: S15) -> int {
    return 15;
}

chosen :: (a: $T, b: T) -> int {
    return 100;
}

Label :: #type,distinct string;

main :: () {
    assert(picked(2) == pick(2), "#procedure_of_call took %", picked(2));

    assert(total34() == 207, "a baked variadic summed to %", total34());

    backing := int.[1, 2, 3, 4, 5, 6, 7, 8];
    view := array_view(backing, 2, 2);

    for view {
        remove it;
        remove it;
    }

    assert(view.count == 0 && backing[1] == 2 && backing[4] == 5, "a second remove left % %", view.count, backing);

    assert(order(.{ tick() }, tick()) == 12, "a literal ran after the call beside it");
    indirect := order;

    assert(indirect(.{ tick() }, tick()) == 34, "the same through a procedure value");
    assert(order(b = tick(), p = .{ tick() }) == 65, "named arguments ran out of written order");
    assert(spread(.{ tick() }, tick(), tick()) == 789, "variadic arguments ran before the literal");

    held := Held.{ a = 7 };
    holder := Holder.{ held = *held, other = 2 };

    {
        using,map(renaming) holder;
        assert(renamed == 7 && other == 2, "a mapped using lost a member behind a pointer");
    }

    height: Height;

    assert(kind(flatten(height)) == "base", "a result of the base type became the variant");

    deferred_name(false);
    assert(seen == "global", "a defer read a name declared below it: %", seen);

    cells = .[.{ 1 }, .{ 2 }];
    sum: Cell;
    read := 0;

    for cells {
        sum = it + it;
        read = read * 1000 + it.x;
    }

    assert(read == 1099, "an operator's writes showed through it: %", read);

    s := SHARED;
    s.third.* = 30;
    s.first.* = 10;
    assert(s.view[2] == 30 && s.view[0] == 10, "pointers into one compile-time block came apart: %", s.view);
    assert(s.end == s.view.data + 4, "the end pointer left its array");
    s.whole[6] = #char "W";
    assert(s.slice == "World", "a slice no longer shares its string: %", s.slice);

    only: int;
    only, _ = 5;
    assert(only == 5, "a discarded target took the value with it");

    Flag :: enum_flags {
        A;
        B;
    }

    one, two: Flag;
    one, two |= .B, .A;
    assert(one == .B && two == .A, "paired compound assignment gave % %", one, two);

    sized := Sized.{ 3 };

    assert(!(3 != sized) && 4 != sized, "!= with the operands of a #symmetric == exchanged");

    assert(both(1) == 30, "a macro's parameter in a list of targets");

    assert(typed(1, T = float64) == float64, "a number beside the type the call names");

    kept_values := KEPT;

    assert((cast(*Player) kept_values.entity).hp == 9, "a base pointer lost what its block holds");
    assert(to_string(kept_values.text).count == 79, "a C string was cut: %", to_string(kept_values.text));
    assert((kept_values.end - 1).* == 4 && (kept_values.end - 4).* == 1, "an end pointer lost its array");
    assert(to_string(NAME) == "hello", "a C string kept %", to_string(NAME));

    for 0..255 assert(UNWRITTEN[it] == 0, "a #run result kept what the heap held before");

    calls = 0;
    assert(placed(int, .{ tick() }, tick(), .{ tick() }) == 123, "a $T before a literal shifted the arguments");

    assert(chosen(S7.{}) == 7 && chosen(1, 2) == 100, "a large set with a bare T picked wrongly");

    dropped: [5] int = .[1, 2, 3, 4, 5];
    left: [] int = dropped;

    for left {
        #insert "if it == 2 then remove it;";
        if it == 4 then remove it;
    }

    assert(left.count == 3, "remove from inserted code left %", left);

    label: Label = xx "a";
    nothing: Label;

    assert((ifx label then 1 else 0) == 1 && !nothing, "a distinct string as a condition");

    #if CPU == .X64 {
        bits: u32;
        #asm { mov.32 moved: gpr, 1.5; mov.32 bits, moved; }
        assert(bits == 0x3FC0_0000, "a float in a 32-bit mov gave %", bits);
    }

    print("ok\n");
}
