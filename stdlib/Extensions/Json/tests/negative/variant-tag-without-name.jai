// test: compile_fail("Json: Doc.shape: `tag` and `content` need a key name, as in `@Json(tag="kind")`")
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
    shape: Variant(Circle, Rect); @Json(tag="")
}

main :: () {
    value: Doc;

    print("%\n", to_json(value));
}
