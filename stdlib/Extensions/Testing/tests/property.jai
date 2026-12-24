// Property tests: what holds on generated inputs, and the counterexamples of what does not.
#import "Basic";
#import "Extensions/Testing";

Prop_Point :: struct {
    x, y: s32;
}

Prop_Color :: enum {
    RED;
    GREEN;
    BLUE;
}

Prop_Shape :: struct {
    name: string;
    corners: [] Prop_Point;
    color: Prop_Color;
    visible: bool;
}

reversed :: (items: [] s64) -> [] s64 {
    result := NewArray(items.count, s64,, temp);
    for items result[items.count - 1 - it_index] = it;

    return result;
}

reversing_twice_is_the_identity :: (items: [] s64) {
    expect_equal(reversed(reversed(items)), items);
} @test @property

addition_commutes :: (a: s32, b: s32) -> bool {
    return cast(s64) a + b == cast(s64) b + a;
} @test @property

tests_may_take_the_test :: (t: *Test, text: string, flag: bool) {
    expect(text.count >= 0);
    expect(flag || !flag);
} @test @property(20)

structs_enums_and_floats_are_generated :: (shape: Prop_Shape, ratio: float64, small: u8, wide: s64) {
    expect(shape.corners.count >= 0);
    expect(cast(s64) shape.color < 3);
    expect(ratio == ratio);
    expect(small <= 255);
    expect(wide >= -9223372036854775807 - 1);
} @test @property

fixed_arrays_and_nested_lists :: (cells: [4] s16, rows: [][] s8) {
    expect_equal(cells.count, 4);
    for rows expect(it.count >= 0);
} @test @property

assume_skips_inputs :: (n: s64) {
    assume(n > 0);
    expect(n > 0);
} @test @property

// A union holds one member at a time: only that one is made, read, compared and shrunk.
Prop_Tag :: enum u8 {
    NUMBER :: 3;
    TEXT;
}

Prop_Tagged :: union kind: Prop_Tag {
    .NUMBER,, number: s64;
    .TEXT,, text: string;
}

Prop_Bits :: union {
    word: u32;
    bytes: [4] u8;
}

unions_hold_one_member :: (tagged: Prop_Tagged, bits: Prop_Bits, list: [] Prop_Tagged) {
    if tagged.kind == .TEXT expect(tagged.text.count >= 0);
    else expect(tagged.kind == .NUMBER);

    expect(bits.word & 0xff == bits.bytes[0]);
    for list expect_equal(it, it);
} @test @property

a_tagged_union_shrinks_within_its_member :: (tagged: Prop_Tagged) {
    expect(tagged.kind != .TEXT || tagged.text.count < 2, "text_too_long");
} @test @property @should_fail(text_too_long)

Prop_Raw :: union {
    pointer: *s64;
    address: u64;
}

a_union_of_pointers_needs_its_own_generator :: (raw: Prop_Raw) {} @test @property @should_fail(member)

// A type the built-in generators cannot make is made by its own, alone or in an array.
Doubling :: struct {
    apply: (x: s64) -> s64;
    input: s64;
}

doubled :: (x: s64) -> s64 {
    return x * 2;
}

doublings :: (rng: *Rng) -> Doubling {
    return .{ doubled, rng_range(rng, -50, 50) };
}

custom_generators_make_types_the_built_in_ones_cannot :: (one: Doubling, many: [] Doubling) {
    expect_equal(one.apply(one.input), one.input * 2);
    for many expect_equal(it.apply(it.input), it.input * 2);
} @test @property @generate(doublings)

even_numbers :: (rng: *Rng) -> s64 {
    return rng_range(rng, -50, 50) * 2;
}

custom_generators_make_the_inputs :: (n: s64) {
    expect_equal(n % 2, 0);
} @test @property @generate(even_numbers)

called_by_hand :: (t: *Test) {
    check :: (n: s64) -> bool {
        return n * 2 == n + n;
    }

    run_property(t, check, 10);
} @test

// Failures: the counterexample is as small as the property allows.
integers_shrink_to_the_boundary :: (n: s64) {
    expect(n < 1000, "n is too big");
} @test @property @should_fail(integers_shrink_to_the_boundary(1000))

negative_integers_shrink_too :: (n: s32) {
    expect(n > -37);
} @test @property @should_fail(negative_integers_shrink_too(-37))

lists_shrink_to_one_element :: (items: [] s64) {
    for items expect(it < 100);
} @test @property @should_fail(lists_shrink_to_one_element([100]))

strings_shrink_to_the_character :: (text: string) -> bool {
    for text if it == #char "Q" return false;
    return true;
} @test @property(400) @should_fail(strings_shrink_to_the_character("Q"))

structs_shrink_member_by_member :: (point: Prop_Point, other: Prop_Point) {
    expect(point.x < 20 || other.y < 20);
} @test @property(400) @should_fail(.{x=20,)

failures_name_the_seed :: (n: bool) {
    expect(false, "always");
} @test @property @should_fail(seed)

failures_say_how_to_rerun :: (n: bool) {
    expect(false, "always");
} @test @property @should_fail(rerun:)

returning_false_fails :: (n: s64) -> bool {
    return n < 5;
} @test @property @should_fail(returned)

asserts_fail_the_input_and_shrink :: (n: s64) {
    assert(n < 50, "too big");
} @test @property @should_fail(asserts_fail_the_input_and_shrink(50))

// A generator that allocates with the context allocator: the values live in temporary storage
// for the trial, so a test that does not free them leaks nothing.
owned_lists :: (rng: *Rng) -> [] s64 {
    list := NewArray(cast(s64) rng_below(rng, 8), s64);
    for *list it.* = cast(s64) rng_below(rng, 100);

    return list;
}

generated_slices_are_not_leaked :: (items: [] s64) {
    expect(items.count < 8);
} @test @property @generate(owned_lists)

// Types that reach themselves, through a pointer, a list, or another type.
Prop_Node :: struct {
    value: s64;
    next: *Prop_Node;
}

Prop_Tree :: struct {
    label: u8;
    left, right: *Prop_Tree;
    children: [] Prop_Tree;
    owner: *Prop_Owner;
}

Prop_Owner :: struct {
    trees: [..] *Prop_Tree;
}

// Enough pointers that without a limit nearly every value would never end.
Prop_Wide :: struct {
    edges: [26] *Prop_Wide;
}

count_trees :: (tree: *Prop_Tree) -> s64 {
    if !tree return 0;

    total := 1 + count_trees(tree.left) + count_trees(tree.right);
    for *tree.children total += count_trees(it);
    if tree.owner for tree.owner.trees total += count_trees(it);

    return total;
}

count_wide :: (wide: *Prop_Wide) -> s64 {
    if !wide return 0;

    total := 1;
    for wide.edges total += count_wide(it);

    return total;
}

most_seen: s64;

types_that_reach_themselves_are_generated :: (t: *Test) {
    most_seen = 0;
    run_property(t, (node: Prop_Node) {
        length := 1;
        next := node.next;

        while next {
            length += 1;
            next = next.next;
        }

        most_seen = max(most_seen, length);
    });
    expect(most_seen >= 3, "the longest list has % nodes", most_seen);

    most_seen = 0;
    run_property(t, (tree: Prop_Tree) {
        most_seen = max(most_seen, count_trees(*tree));
    });
    expect(most_seen >= 10 && most_seen <= 1000, "the largest tree has % nodes", most_seen);

    most_seen = 0;
    run_property(t, (wide: Prop_Wide) {
        most_seen = max(most_seen, count_wide(*wide));
    });
    expect(most_seen >= 10 && most_seen <= 1000, "the largest wide tree has % nodes", most_seen);
} @test

// How many trials had something in each member that leads to more trees, in order of declaration.
members_seen: [4] s64;

every_member_of_a_tree_gets_a_share_of_it :: (t: *Test) {
    members_seen = .[0, 0, 0, 0];
    run_property(t, (tree: Prop_Tree) {
        if tree.left members_seen[0] += 1;
        if tree.right members_seen[1] += 1;
        if tree.children.count members_seen[2] += 1;
        if tree.owner && tree.owner.trees.count members_seen[3] += 1;
    });

    for members_seen expect(it >= 25, "member % holds something in % of 100 trees", it_index, it);
} @test

a_tree_shrinks_to_one_child :: (tree: Prop_Tree) {
    expect(tree.children.count == 0);
} @test @property @"should_fail(children=[Prop_Tree.{label=0, left=null, right=null, children=[], owner=null}])"

// A generator may return a value that leads back to itself.
rings :: (rng: *Rng) -> Prop_Node {
    first := New(Prop_Node);
    last := first;

    for 1..rng_range(rng, 1, 5) {
        node := New(Prop_Node);
        node.value = it;
        last.next = node;
        last = node;
    }

    last.next = first;

    return first.*;
}

a_ring_stays_a_ring :: (node: Prop_Node) {
    start := node.next;
    next := start.next;
    steps := 1;

    while next != start && steps < 10 {
        next = next.next;
        steps += 1;
    }

    expect(steps >= 2 && steps <= 6, "back after % steps", steps);
} @test @property @generate(rings)

a_ring_is_printed_once :: (node: Prop_Node) {
    expect(node.next == null);
} @test @property @generate(rings) @should_fail(<cycle>)

// A property may write to what it is given: the input it is judged on, and the next try, are unchanged.
Prop_Texts :: struct {
    name: string;
    lines: [] string;
}

overwrite :: (text: string) -> string {
    before := copy_temporary_string(text);
    for *cast([] u8) text it.* = #char "Z";
    return before;
}

a_changed_string_is_reported_as_it_was_made :: (text: string) {
    before := overwrite(text);
    for before expect(it < #char "a" || it > #char "z", "lower case");
} @test @property @should_fail(a_changed_string_is_reported_as_it_was_made("a"))

a_changed_inner_string_is_reported_as_it_was_made :: (texts: Prop_Texts) {
    for texts.lines {
        before := overwrite(it);
        for before expect(it < #char "a" || it > #char "z", "lower case");
    }
} @test @property @"should_fail(lines=[\"a\"])"
