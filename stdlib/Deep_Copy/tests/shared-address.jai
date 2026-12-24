// Ours: references of different sizes that start at one address each get all of their data
#import "Basic";
D :: #import "Deep_Copy";

Base :: struct {
    a: s64;
}

Derived :: struct {
    using #as base: Base;
    b, c: s64;
}

Item :: struct {
    a, b: s64;
}

Root :: struct {
    short_text: string;
    long_text: string;
    two: [] s64;
    five: [] s64;
    first: *Item;
    items: [] Item;
    base: *Base;
    derived: *Derived;
    long_again: string;
    five_again: [] s64;
    derived_again: *Derived;
}

main :: () {
    text := copy_string("hello, wide world");
    numbers := s64.[1, 2, 3, 4, 5];
    items := Item.[.{ 1, 10 }, .{ 2, 20 }, .{ 3, 30 }];
    derived: Derived;
    derived.a = 7;
    derived.b = 8;
    derived.c = 9;

    root: Root;
    root.short_text = .{ 5, text.data };
    root.long_text = text;
    root.two = .{ 2, numbers.data };
    root.five = numbers;
    root.first = items.data;
    root.items = items;
    root.base = *derived.base;
    root.derived = *derived;
    root.long_again = text;
    root.five_again = numbers;
    root.derived_again = *derived;

    copy := D.Deep_Copy(*root, .{});

    print("% | %\n", copy.short_text, copy.long_text);
    print("% %\n", copy.two, copy.five);
    print("% %\n", copy.first.*, copy.items);
    print("% % % %\n", copy.base.a, copy.derived.a, copy.derived.b, copy.derived.c);

    // The longer copy is the one that later references share.
    assert(copy.long_again.data == copy.long_text.data && copy.five_again.data == copy.five.data);
    assert(copy.derived_again == copy.derived);
    print("ok\n");
}

//= stdout
//| hello | hello, wide world
//| [1, 2] [1, 2, 3, 4, 5]
//| {1, 10} [{1, 10}, {2, 20}, {3, 30}]
//| 7 7 8 9
//| ok
