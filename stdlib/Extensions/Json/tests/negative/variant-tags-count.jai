// test: compile_fail("Json: Doc.shape: `tags` must give one tag per case: it has 1 and the Variant has 2 cases")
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
    shape: Variant(Circle, Rect); @Json(tags("circle"))
}

main :: () {
    value: Doc;

    print("%\n", to_json(value));
}
