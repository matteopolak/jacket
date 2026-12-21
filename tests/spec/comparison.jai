// Checks the rules of docs/spec/expressions/comparison.md.
#import "Basic";

Point :: struct {
    x, y: int;
}

Other :: struct {
    x, y: int;
}

LIMIT :: 5;

next_calls := 0;

next_index :: () -> int {
    next_calls += 1;
    return next_calls;
}

pair :: () -> int, int {
    return 3, 4;
}

main :: () {
    // Statement form: an assignment is also a value; chains group to the right and the target is read once.
    chain_a, chain_b := 0, 0;

    chain_a = chain_b = 5;
    assert(chain_a == 5 && chain_b == 5);
    negated := 0;
    inner := 4;

    negated = -(inner = 6);
    assert(inner == 6 && negated == -6);
    shifted := 1;
    shifted_copy := (shifted <<= 2);

    assert(shifted == 4 && shifted_copy == 4);
    cells: [4] int;
    step := 0;
    cells[(step += 1)] = 9;
    assert(step == 1 && cells[1] == 9);
    next_calls = 0;
    cells[next_index()] += 5;
    assert(next_calls == 1 && cells[1] == 14);
    cells[next_index()] = cells[next_index()] = 2;
    assert(next_calls == 3 && cells[2] == 2 && cells[3] == 2);

    // Assignment operators: `:=` declares, `=` assigns and `+=` increments.
    fill_weight_total := 10;
    child_size := 4;
    new_fill_weight := fill_weight_total + child_size;

    assert(new_fill_weight == 14);
    new_fill_weight += 1;
    new_fill_weight -= 3;
    assert(new_fill_weight == 12);

    // Assignment copies memory from the source to the destination.
    source := Point.{ 1, 2 };
    destination := Point.{ 9, 9 };
    destination = source;
    source.x = 100;
    assert(destination.x == 1 && destination.y == 2);

    // An array built locally is assigned element by element to the destination.
    local_values := int.[4, 5, 6];
    target: [3] int;
    target = local_values;
    local_values[0] = 0;
    assert(target[0] == 4 && target[2] == 6);

    // Pointers and assignment: the pointee is read through a dereference and written through the pointer.
    value := 3;
    pointer := *value;
    pointer.* = 8;
    pointer.* += 2;
    assert(value == 10);

    // Multiple assignment: comma-separated targets take comma-separated values.
    a, b := 0, 0;
    a, b = 1, 2;
    assert(a == 1 && b == 2);
    // A single literal or named constant on the right is assigned to every target.
    a, b = 7;
    assert(a == 7 && b == 7);
    a, b = LIMIT;
    assert(a == LIMIT && b == LIMIT);
    // A call that returns several values fills the targets.
    a, b = pair();
    assert(a == 3 && b == 4);
    // Every assignment operator works on each listed variable.
    a, b += 10, 20;
    assert(a == 13 && b == 24);
    a, b *= 2, 3;
    assert(a == 26 && b == 72);
    // Comma-separated assignment is syntax only: both right-hand values are read before either target is written.
    first, second := 1, 2;
    first, second = second, first;
    assert(first == 2 && second == 1);

    // Comparison: numbers of different types compare by value, including an integer against a float.
    whole := 2;
    real: float = 2;

    assert(whole == real && 3 < 3.5 && 1 == 1.0 && whole != 3);
    small: s8 = -1;
    wide: s64 = -1;

    assert(small == wide);

    // Strings: equal when byte-for-byte identical; different lengths are unequal.
    text := "abc";

    assert(text == "abc" && text != "abd" && text != "ab" && "" == "" && text != "");
    built := join("a", "bc");

    assert(built == text);

    // Struct types: two names for one struct compare equal, different structs do not.
    Alias :: Point;

    assert(Alias == Point && Point != Other);

    // Inline assembly: `x: gpr === c` binds the name `x` to the C register.
    #if CPU == .X64 {
        from_register := 0;

        #asm {
            x: gpr === c;
            mov x, 5;
            mov from_register, x;
        }

        assert(from_register == 5);
    }

    // Booleans and pointers compare with `==` and `!=`.
    yes := true;

    assert(yes == true && yes != false && pointer == *value && pointer != null);
}

join :: (left: string, right: string) -> string {
    return tprint("%1%2", left, right);
}
