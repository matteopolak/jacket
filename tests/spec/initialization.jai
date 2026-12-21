// Spec conformance: docs/spec/basics/initialization.md
#import "Basic";

Inner :: struct {
    n: int;
    p: *int;
}

Record :: struct {
    id: int;
    ratio: float64;
    flag: bool;
    name: string;
    inner: Inner;
    items: [3] int;
    handle: *void;
    count := 7;
    label := "default";
}

// A global without an initializer is zero; a constant initializer is allowed.
zero_global: int;
zero_record: Record;
constant_global := 12 + 30;

// `---` on a global also skips the default; the program writes it before reading it.
raw_global: int = ---;

main :: () {
    // Default initialization: every variable starts at zero, pointers at null.
    i: int;
    f: float32;
    b: bool;
    s: string;
    ptr: *int;

    assert(i == 0 && f == 0 && !b && s.count == 0 && ptr == null);

    r: Record;

    assert(r.id == 0 && r.ratio == 0 && !r.flag && r.name.count == 0);
    assert(r.inner.n == 0 && r.inner.p == null && r.handle == null);
    assert(r.items[0] == 0 && r.items[1] == 0 && r.items[2] == 0);

    // Members with an initializer start at it.
    assert(r.count == 7 && r.label == "default");

    // Globals follow the same rule.
    assert(zero_global == 0 && zero_record.id == 0 && zero_record.count == 7);
    assert(constant_global == 42);

    // An array of structs initializes every element.
    many: [4] Record;
    for many assert(it.count == 7 && it.inner.p == null);

    // `---` leaves the declaration uninitialized: the program must write before it reads.
    raw: int = ---;
    raw = 5;
    assert(raw == 5);

    raw_global = 8;
    assert(raw_global == 8);

    buffer: [16] u8 = ---;

    memset(buffer.data, 3, buffer.count);
    assert(buffer[0] == 3 && buffer[15] == 3);

    big: Record = ---;
    big = .{};
    assert(big.count == 7);

    // Initialization can be written in line.
    inline_value: int = 3 * 4;
    inline_record := Record.{ id = 9, name = "nine" };

    assert(inline_value == 12 && inline_record.id == 9 && inline_record.name == "nine");
    assert(inline_record.count == 7);

    // initializer_of yields the procedure that supplies a struct's default values.
    filled: Record = ---;

    initializer_of(Record)(*filled);
    assert(filled.count == 7 && filled.label == "default" && filled.id == 0);
}

// not yet: the page says a non-constant global declaration accepts only a constant initial value,
// but `global_value := compute();` at file scope is accepted and runs at startup.
//
//     global_value := compute();
