// Ours: a lambda written in the body of another lambda that is passed to a polymorphic procedure takes its own result
// type, not the one its enclosing lambda was instantiated with.
#import "Basic";

map :: (array: [] $T, f: (T) -> $R) -> [] R {
    result: [..] R;
    for array array_add(*result, f(it));
    return result;
}

halves :: (s: string) -> [] string {
    result: [..] string;
    array_add(*result, s);
    array_add(*result, s);
    return result;
}

main :: () {
    lines := string.["ab", "cde"];
    nested := map(lines, line => map(halves(line), part => part.count));

    assert(nested.count == 2);
    assert(nested[0].count == 2 && nested[1].count == 2);
    assert(nested[0][0] == 2 && nested[1][1] == 3);
    print("ok\n");
}
