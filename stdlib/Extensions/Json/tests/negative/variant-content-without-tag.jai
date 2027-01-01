// test: compile_fail("Json: Doc.shape: `content` needs `tag`, as in `@Json(tag="t", content="c")`")
#import "Basic";
#import "Extensions/Json";
#import "Extensions/Variant";

Circle :: struct {
    radius: int;
}

Rect :: struct {
    width: int;
    height: int;
}

Doc :: struct {
    shape: Variant(Circle, Rect); @Json(content="c")
}

main :: () {
    value: Doc;

    print("%\n", to_json(value));
}
