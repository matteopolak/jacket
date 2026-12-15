// test: compile_fail("Json: Doc.shape: `flatten` needs a struct field, not the struct `Variant`")
#import "Basic";
#import "Extensions/Json";
#import "Extensions/Variant";

Circle :: struct {
    radius: int;
}

Rect :: struct {
    width: int;
}

Doc :: struct {
    count: int;
    shape: Variant(Circle, Rect); @json(flatten)
}

main :: () {
    value: Doc;

    text := to_json(value);
    defer free(text);
    print("%\n", text);
}
