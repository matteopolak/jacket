// Conformance for docs/language/varargs.md.
#import "Basic";

// Declaration: `..` before the element type.
sum :: (args: .. int) -> int {
    total := 0;
    for args total += it;
    return total;
}

describe :: (format: string, args: .. Any) -> int {
    return args.count;
}

// Array representation: the variadic parameter is an array.
count_of :: (args: .. int) -> int {
    return args.count;
}

data_is_null :: (args: .. int) -> bool {
    return args.data == null;
}

third_of :: (args: .. int) -> int {
    return args[2];
}

// Argument matching: named parameters take their arguments first, the rest collect.
labelled :: (label: string, count: int, rest: .. string) -> string {
    result := label;
    for rest result = tprint("%0%", result, it);
    return result;
}

first_type :: (args: .. Any) -> *Type_Info {
    return args[0].type;
}

// Spreading: an existing array supplies the variadic arguments.
forward :: (args: .. int) -> int {
    return sum(..args);
}

// Variadic arguments with a polymorphic element type.
poly_count :: (args: .. $T) -> int {
    return args.count;
}

main :: () {
    // Declaration.
    assert(sum(1, 2, 3) == 6 && sum() == 0, "declaration and call");
    assert(describe("fmt", 1, "two", 3.0) == 3, "args of Any");

    // Array representation.
    assert(count_of(4, 5, 6, 7) == 4 && count_of() == 0, "the arguments form an array");
    assert(data_is_null(), "an empty variadic is an empty array");
    assert(!data_is_null(1) && third_of(10, 20, 30) == 30, "the elements are indexable");

    // Argument matching.
    assert(labelled("a", 1) == "a" && labelled("a", 1, "b", "c") == "abc", "arguments beyond the named parameters are collected");
    assert(first_type(1, "s") == type_info(int), "type information of the first Any");
    assert(first_type("s") == type_info(string), "an Any holds a string");

    // Spreading.
    values := int.[4, 5, 6];
    assert(sum(..values) == 15 && forward(..values) == 15 && forward(1, 2) == 3, "spreading an array into a variadic");
    view: [] int = values;
    assert(sum(..view) == 15, "spreading a view");

    // Polymorphic element type.
    assert(poly_count(1, 2, 3) == 3 && poly_count("a") == 1, "a variadic with a polymorphic element type");
    assert(poly_count(..values) == 3, "spreading into a polymorphic variadic");

    print("ok\n");
}
