// Ours: `inline` procedures, which `direct` replaces by their bodies. Every way of running this
// gives the same output and the same failure reports; the argument picks a failing case.
#import "Basic";

Pair :: struct {
    a: int;
    b: int;
}

first :: inline (p: *Pair) -> int {
    return p.a;
}

first_unchecked :: inline (p: *Pair) -> int #no_abc {
    return p.a;
}

sum :: inline (p: Pair) -> int {
    return p.a + p.b;
}

swapped :: inline (p: Pair) -> int, int {
    return p.b, p.a;
}

same :: inline (x: int) -> int {
    return x;
}

// A chain: each level lands in the one above.
twice :: inline (x: int) -> int {
    return same(x) + same(x);
}

fill :: inline (p: *Pair) {
    local: [4] int;
    local[1] = p.a;
    local[2] = p.b;
    p.a = local[2];
    p.b = local[1];
}

item :: inline (items: [] int, at: int) -> int {
    return items[at];
}

item_unchecked :: inline (items: [] int, at: int) -> int #no_abc {
    return items[at];
}

traced :: () {
    node := context.stack_trace;

    while node {
        print("% % ", node.info.name, node.line_number);
        node = node.next;
    }

    print("\n");
}

through :: inline () {
    traced();
}

// Called only by calls that say `inline`, so no code of its own is left.
asked :: (x: int) -> int {
    return x + 1;
}

// Declared `inline`, but its only call says not to.
declined :: inline (x: int) -> int {
    return x * 2;
}

current :: () -> Allocator {
    return context.allocator;
}

caller_unchecked :: (p: *Pair) -> int #no_abc {
    return first(p);
}

main :: () {
    args := get_command_line_arguments();
    which := ifx args.count > 1 then args[1] else "";
    pair := Pair.{ 3, 4 };
    nothing: *Pair;
    items: [3] int = .[10, 20, 30];
    past := 3 + args.count - args.count;

    b, a := swapped(pair);

    fill(*pair);
    print("% % % % % % %\n", first(*pair), sum(pair), b, a, twice(21), item(items, 2), caller_unchecked(*pair));
    print("% %\n", first_unchecked(*pair), item_unchecked(items, 1));
    through();
    print("% % % %
", inline asked(1), no_inline declined(2), inline asked(same(3)), inline asked(no_inline same(4)));
    print("%
", inline asked(5,, allocator = current()));

    if which == {
        case "null"; print("%\n", first(nothing));
        case "null-unchecked-caller"; print("%\n", caller_unchecked(nothing));
        case "bounds"; print("%\n", item(items, past));
    }
}
