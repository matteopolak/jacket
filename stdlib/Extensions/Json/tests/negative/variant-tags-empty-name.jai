// test: compile_fail("Json: Doc.shape: `tags` needs the tag of each case")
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
    shape: Variant(Circle, Rect); @Json(tags("a", "", "b"))
}

main :: () {
    value: Doc;

    print("%\n", to_json(value));
}
