// Conformance for docs/spec/types/unions.md.
#import "Basic";

// Declaration: `union` where a struct declaration would say `struct`.
Bits :: union {
    i: s32;
    f: float;
    b: [4] u8;
}

Mixed :: union {
    small: u8;
    big: [3] u16;
    wide: s64;
}

// A union may contain anonymous structs, nested ones included.
Pair_Or_Word :: union {
    word: u64;
    struct {
        low: u32;
        high: u32;
    }
    parts: struct {
        lo: u16;
        hi: struct {
            a: u8;
            b: u8;
        };
    };
}

// Anonymous unions inside a struct.
Color :: struct {
    union {
        using parts: struct {
            r, g, b, a: u8;
        };
        bytes: [4] u8;
        word: u32;
    }
}

Holds_Union :: struct {
    tag: u8;
    value: Bits;
}

Empty_Union :: union {}

// Tagged unions.
Shape :: enum u8 {
    NONE;
    CIRCLE;
    RECT;
}

Item :: union shape: Shape {
    .CIRCLE,, radius: float64;
    .RECT,, size: struct {
        w: s32;
        h: s32;
    };
}

Defaulted :: union shape: Shape = .RECT {
    .CIRCLE,, radius: float64;
    .RECT,, size: struct {
        w: s32;
        h: s32;
    };
}

Inferred :: union shape := Shape.CIRCLE {
    .CIRCLE,, radius: float64;
    .RECT,, size: struct {
        w: s32;
        h: s32;
    };
}

area :: (item: Item) -> float64 {
    if item.shape == {
        case .CIRCLE; return 3 * item.radius * item.radius;
        case .RECT; return cast(float64) (item.size.w * item.size.h);
        case; return 0;
    }
}

main :: () {
    #assert size_of(Empty_Union) == 0;

    // Declaration: also inside a procedure.
    Local :: union {
        x: s32;
        y: float;
    }

    loc: Local;
    loc.y = 2.0;
    assert(loc.x != 0 && size_of(Local) == 4, "a union declared inside a procedure");

    // Memory layout: all members share the start of the union.
    for type_info(Mixed).members assert(it.offset_in_bytes == 0, "members at offset 0");

    assert(size_of(Mixed) == 8, "the size of the largest member");

    Wrap :: struct {
        c: u8;
        m: Mixed;
    }

    assert(type_info(Wrap).members[1].offset_in_bytes == 8, "alignment of the most aligned member");

    // Only one member is active at a time; writing one is visible through the others.
    u: Bits;
    u.f = 1.0;
    assert(u.i == 1065353216 && u.b[3] == 0x3f && size_of(Bits) == 4, "members share memory");

    pw: Pair_Or_Word;
    pw.word = 0x0000000200000001;
    assert(pw.low == 1 && pw.high == 2 && pw.parts.lo == 1 && pw.parts.hi.a == 0, "anonymous and nested structs inside a union");

    // A struct holds all of its fields at the same time.
    assert(size_of(Holds_Union) == 8, "a struct with a union value");
    h: Holds_Union;
    h.tag = 1;
    h.value.i = 5;
    copy := h;

    h.value.i = 6;
    assert(copy.value.i == 5 && copy.tag == 1, "copying the struct copies the whole union");

    // Anonymous unions.
    c: Color;
    c.word = 0x04030201;
    assert(c.r == 1 && c.a == 4 && c.parts.g == 2 && c.bytes[3] == 4 && size_of(Color) == 4, "anonymous union in a struct");

    // Initialization: exactly one member names the active one.
    init := Bits.{ f = 1.0 };

    assert(init.i == 1065353216, "a literal that initializes one member");
    first := Bits.{ 7 };

    assert(first.i == 7, "a positional literal sets the first member");
    one_byte := Mixed.{ small = 9 };

    assert(one_byte.small == 9 && one_byte.big[1] == 0 && one_byte.wide == 9, "the other members see the same storage");

    // Tagged unions: represented as a struct; the tag is its first member.
    info := type_info(Item);

    assert(info.type == .STRUCT, "a tagged union is represented as a struct");
    assert(info.members[0].name == "shape" && info.members[0].offset_in_bytes == 0, "the tag comes first");
    assert(info.members[1].offset_in_bytes == 8 && info.members[2].offset_in_bytes == 8 && size_of(Item) == 16, "variants share one offset");
    assert(info.members.count == 3 && info.members[1].name == "radius" && info.members[2].name == "size", "members are the tag, then each variant");

    // Code switches on the tag to tell the variants apart.
    circle: Item = .{ shape = .CIRCLE, radius = 2 };
    rect: Item = .{ shape = .RECT, size = .{ 3, 4 } };

    assert(area(circle) == 12 && area(rect) == 12, "switching on the tag");
    rect.shape = .CIRCLE;
    rect.radius = 2.5;
    assert(rect.radius == 2.5, "variants are reachable directly");

    // The tag default and the tag type.
    d: Defaulted;
    n: Inferred;

    assert(d.shape == .RECT && n.shape == .CIRCLE, "a tag default, explicit or inferred type");
    assert(type_info(Inferred).members[0].type == type_info(Shape), "inferred tag type");

    // Tagged-union flags and bindings: each tag maps to its value slot at compile time.
    flags := info.textual_flags;

    assert((flags & .UNION) != 0 && (flags & .UNION_IS_TAGGED) != 0, "tagged-union flags");
    assert(info.tagged_union_bindings.count == 2, "one binding per tag");

    for info.tagged_union_bindings {
        if it.constant_value == xx Shape.CIRCLE assert(it.member_index == 1, "circle binds to radius");
        else if it.constant_value == xx Shape.RECT assert(it.member_index == 2, "rect binds to size");
        else assert(false, "unexpected tag");
    }

    print("ok\n");
}
