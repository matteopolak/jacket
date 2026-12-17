#import "Basic";

collect :: () {
    builder: String_Builder;
    names: [..] string;

    defer array_free(names);
    array_add(*names, "a");
    append(*builder, "b");
    assert(names.count == 1 && builder_to_string(*builder) == "b");
}

main :: () {
    collect();
    print("ok\n");
}
