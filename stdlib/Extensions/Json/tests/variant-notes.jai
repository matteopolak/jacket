// The notes that choose how a Variant is tagged are accepted on a field of a variant, an array or
// a table of variants. The programs in negative/ each break one of the rules.
//
//     jaic stdlib/Extensions/Json/tests/variant-notes.jai -interp

#import "Basic";
#import "Hash_Table";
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
    internal: Variant(Circle, Rect); @Json(tag="kind")
    adjacent: Variant(Circle, Rect); @Json(tag="t", content="c")
    untagged: Variant(Circle, Rect); @Json(untagged)
    named: Variant(Circle, Rect); @Json(tags("a", "b"))
    list: [..] Variant(Circle, Rect); @Json(tag="kind")
    by_name: Table(string, Variant(Circle, Rect)); @Json(tags("c", "r"))
}

main :: () {
    value: Doc;

    text := to_json(value);

    assert(text.count > 0);
    print("ok\n");
}

//= stdout
//| ok
//= stderr
