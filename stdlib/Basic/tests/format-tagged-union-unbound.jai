// Ours: a tag with no member, such as the zero of a union just declared, prints alone.
#import "Basic";

Kind :: enum u8 {
    NONE;
    NUMBER;
}

Value :: struct {
    union kind: Kind {
        .NUMBER,, number: int;
    }
}

main :: () {
    value: Value;

    assert(tprint("%", value) == "{{NONE}}");

    value.kind = cast(Kind) 9;
    assert(tprint("%", value) == "{{(enum out of range: 9)}}");

    value.kind = .NUMBER;
    value.number = 3;
    assert(tprint("%", value) == "{{NUMBER, 3}}");
    print("ok\n");
}

//= stdout
//| ok
