// An untyped `.{...}` stored through a Soa index is built as the element type.
#import "Basic";
S :: #import "Soa";

Item :: struct {
    value: s64;
}

main :: () {
    values: S.Soa(Item, 2);
    values[0] = .{ 17 };
    values[1] = .{ value = 23 };
    print("% %\n", values[0].value, values[1].value);
}
