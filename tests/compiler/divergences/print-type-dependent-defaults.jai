// print_type_to_builder leaves out parameters equal to their defaults, separators included.

#import "Basic";

Dependent :: struct(first: int = 3, second: int = first + 1) {
    value: int;
}

main :: () {
    builder: String_Builder;

    print_type_to_builder(*builder, type_info(Dependent(3, 9))); // first is 3, its default
    s := builder_to_string(*builder);

    print("printed: % (want Dependent(second=9))\n", s);
    assert(s == "Dependent(second=9)"); // no leading ", "
    print("ok\n");
}
