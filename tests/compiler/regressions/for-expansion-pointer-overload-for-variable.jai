// A type with a `for_expansion` for the value and another for a pointer to it: a loop over a
// variable or a member expands the pointer overload, and a loop over a value that has no address
// (a call's result) the by-value one.
#import "Basic";

Box :: struct {
    items: [3] s64;
}

for_expansion :: (box: Box, body: Code, flags: For_Flags) #expand {
    for i: 0..2 {
        `it_index := i;
        `it := box.items[i];
        #insert body;
    }
}

for_expansion :: (box: *Box, body: Code, flags: For_Flags) #expand {
    for i: 0..2 {
        `it_index := i;
        `it := *box.items[i];
        #insert body;
    }
}

Holder :: struct {
    box: Box;
}

make_box :: () -> Box {
    return .{ .[4, 5, 6] };
}

main :: () {
    box := Box.{ .[1, 2, 3] };
    holder := Holder.{ box };
    sum := 0;

    for x: make_box() sum += x;

    assert(sum == 15);

    for x: box x.* *= 10;
    for *x: box x.* += 1;

    assert(box.items[2] == 31);

    for x: holder.box x.* += 5;

    assert(holder.box.items[0] == 6);
    print("ok\n");
}
// Cites: [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel], [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:59:49]
