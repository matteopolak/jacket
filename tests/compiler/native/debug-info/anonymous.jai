// Ours: the debug information jaic writes for members a struct reaches without naming them

#import "Basic";

Header :: struct {
    header_id: int;
}

Value :: struct {
    using Header;

    kind: int;
    union {
        integer: s64;
        real:    float64;
        struct {
            low_half:  u32;
            high_half: u32;
        }
    }
}

Raw :: union {
    bits: u64;
    struct {
        first:  u32;
        second: u32;
    }
}

main :: () {
    v: Value;
    r: Raw;

    r.bits = 5;

    v.header_id = 3;
    v.kind      = 1;
    v.integer   = 42;
    print("% % % %\n", v.header_id, v.kind, v.integer, r.second);
}
