// Cites: [@gmoshkin/log_viewer, main.jai:4489]
// A baked procedure parameter whose type is polymorphic, `$f: (T, T) -> $R`, takes a lambda: the lambda is instantiated
// for the element type, its body binds `$R` and it is the constant.
#import "Basic";

Anchor :: struct {
    line_index: int;
}

sort_by :: inline (array: [] $T, $f: (T, T) -> $R) -> [] T {
    for 1..array.count - 1 {
        j := it;

        while j > 0 && (inline f(array[j], array[j - 1])) < 0 {
            swap := array[j];
            array[j] = array[j - 1];
            array[j - 1] = swap;
            j -= 1;
        }
    }

    return array;
}

main :: () {
    anchors: [..] Anchor;

    array_add(*anchors, .{ 3 });
    array_add(*anchors, .{ 1 });
    array_add(*anchors, .{ 2 });
    sort_by(anchors, (l, r) => l.line_index - r.line_index);
    assert(anchors[0].line_index == 1 && anchors[1].line_index == 2 && anchors[2].line_index == 3);
    print("ok\n");
}
