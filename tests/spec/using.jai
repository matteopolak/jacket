// Conformance for docs/spec/basics/using.md.
#import "Basic";

// Imports: `,only`, `,except`, `,map` and their combination.
using,only(join) Joined :: #import "String";
using,except(sin) Trig :: #import "Math";

rename :: (names: [] string) {
    for *names {
        if it.* == "contains" it.* = "has_text";
        if it.* == "starts_with" it.* = "";
    }
}

using,map(rename) Renamed :: #import "String";

// Struct members: `using`, `#as`, several `using` members, and a pointer.
Base :: struct {
    id: int = 7;
    tag: u8;
    LIMIT :: 3;
}

Derived :: struct {
    using #as base: Base;
    extra: int;
}

Flipped :: struct {
    #as using base: Base;
}

Slide_Item :: struct {
    x: int;
}

Interface_A :: struct {
    a: int;
}

Interface_B :: struct {
    b: int;
}

Slide_Text :: struct {
    using #as item: Slide_Item;
    using ia: Interface_A;
    using #as ib: Interface_B;
    text: string;
}

Meta :: struct {
    count: int;
}

Owner :: struct {
    using meta: *Meta;
}

Mode :: enum {
    A;
    B;
}

Settings :: struct {
    mode: Mode;
    extra: int = 7;
}

Tuned :: struct {
    using settings: Settings;
    mode = .B;
}

Nested :: struct {
    using #as settings: Settings;
    settings.extra = 40;
}

Shadow :: struct {
    using base: Base;
    id: int = 99;
}

get_id :: (b: *Base) -> int {
    return b.id;
}

get_id_value :: (b: Base) -> int {
    return b.id;
}

item_x :: (item: Slide_Item) -> int {
    return item.x;
}

set_b :: (ib: *Interface_B, b: int) {
    ib.b = b;
}

Wrapped :: struct(T: Type) {
    tag: T;
    using #as item: Slide_Item;
}

Poly_Base :: struct(T: Type) {
    value: T;
}

Poly_Holder :: struct {
    tag: u8;
    using #as base: Poly_Base(int);
}

// An anonymous struct lends its own `#as` members to the struct around it.
Unnamed_Holder :: struct {
    tag: u8;
    union {
        #as using base: Base;
        raw: u64;
    }
    using origin: struct {
        at: int;
    }
}

poly_value :: (b: *Poly_Base($T)) -> T {
    return b.value;
}

poly_restricted :: (b: *$T/Poly_Base) -> int {
    return xx b.value;
}

// Parameters: a `using` parameter, with a pointer type too.
Pt :: struct {
    x: int;
    y: int;
}

move :: (using p: *Pt, dx: int) {
    x += dx;
}

sum_pt :: (using p: Pt, extra: int) -> int {
    return x + y + extra;
}

foo_2 :: (foo: Pt) -> int {
    using foo;
    return y;
}

// Top-level `using` of a variable, a struct instance and an enum member set.
Config :: struct {
    level: int = 4;
}

using file_config := Config.{ level = 6 };

Fruit :: enum {
    APPLE;
    MANGO;
}

Basket :: struct {
    tag: Fruit;
}

// A struct with only constants can be used.
Constants :: struct {
    ALPHA :: 10;
    BETA :: 20;
}

using Constants;

main :: () {
    // Statements: members written without the operand.
    pt := Pt.{ 1, 2 };

    {
        using pt;
        y = 30;
        assert(x == 1 && y == 30, "using a struct instance in a block");
    }

    assert(pt.y == 30 && foo_2(pt) == 30, "writes reach the operand");

    {
        using Pt.{ 7, 8 };
        x += 1;
        assert(x == 8 && y == 8, "a value used by value is a local copy");
    }

    nested := Slide_Text.{ item = .{ 5 } };

    {
        using nested.item;
        assert(x == 5, "using a dotted path");
    }

    basket := Basket.{ .MANGO };

    {
        using basket.tag;
        hit := false;

        if basket.tag == {
            case APPLE; hit = false;
            case MANGO; hit = true;
        }

        assert(hit, "using an enum value brings in its members");
    }

    // Declarations: the shorthand forms.
    {
        using local := Pt.{ 4, 5 };
        assert(x == 4 && local.y == 5, "using on a declaration");
    }

    raw := cast(*void) *pt;

    {
        using view := cast(*Pt) raw;
        assert(x == 1 && y == 30, "using bound to the result of a cast");
    }

    assert(ALPHA + BETA == 30, "a struct of only constants can be used");

    // Struct members: promoted members, constants, flags.
    d: Derived;

    assert(d.id == 7 && d.base.id == 7 && Derived.LIMIT == 3, "promoted member and constant");
    d.id = 8;
    assert(d.base.id == 8, "the promoted name is the same storage");
    assert(get_id(*d) == 8 && get_id_value(d) == 8, "#as converts to the embedded type, by pointer and by value");

    fl: Flipped;

    assert(get_id(*fl) == 7, "#as using and using #as are the same");

    f := type_info(Derived).members[0].flags;

    assert((f & .USING) != 0 && (f & .AS) != 0, "the member carries the using and as flags");

    // Several using members.
    st := Slide_Text.{ text = "t" };
    st.x = 1;
    st.a = 2;
    st.b = 3;
    assert(st.item.x + st.ia.a + st.ib.b == 6 && st.x + st.a + st.b == 6, "several using members, short and full paths");

    // The containing struct can be passed for a parameter of an `#as` member's type, by value
    // and through a pointer, which points at the member wherever it sits in the struct.
    set_b(*st, 30);
    assert(item_x(st) == 1 && st.ib.b == 30, "an #as member converts by value and by pointer");

    w: Wrapped(u16);
    w.x = 4;
    assert(item_x(w) == 4 && cast(*void) *w.item != cast(*void) *w, "an #as member of a polymorphic struct converts");

    ph: Poly_Holder;
    ph.value = 11;
    assert(poly_value(*ph) == 11 && poly_restricted(*ph) == 11, "an #as member of a polymorphic type matches its parameter");

    uh: Unnamed_Holder;
    uh.id = 6;
    uh.at = 13;
    origin: type_of(uh.origin) = uh;

    assert(get_id(*uh) == 6 && origin.at == 13, "a struct converts to and through its anonymous members");

    // A pointer member promotes the pointee and writes through it.
    m: Meta;
    o: Owner;
    o.meta = *m;
    o.count = 12;
    assert(m.count == 12 && o.count == 12, "using a pointer member");

    // A default may be overridden through a promoted name; the others keep theirs.
    t: Tuned;
    nt := New(Tuned);

    assert(t.mode == .B && nt.mode == .B && t.extra == 7, "override of a promoted default");
    free(nt);

    // A default of a promoted member can be overridden through a dotted path.
    nd: Nested;

    assert(nd.extra == 40 && nd.mode == .A, "override through a dotted path");

    // A direct member shadows a promoted one.
    sh: Shadow;

    assert(sh.id == 99 && sh.base.id == 7, "a direct member shadows a promoted one");

    // Parameters.
    move(*pt, 4);
    assert(pt.x == 5, "using on a pointer parameter");
    assert(sum_pt(Pt.{ 1, 2 }, 3) == 6, "using on a by-value parameter next to a plain one");

    // Name lookup: the names go into the scope of the using; a struct member lookup prefers the member.
    assert(level == 6, "file-scope using of a variable");
    level = 9;
    assert(file_config.level == 9, "the same variable");

    two_level := Slide_Text.{};

    {
        using two_level;
        a = 4;
        assert(ia.a == 4 && two_level.a == 4, "names from a value two levels deep");
    }

    // Declarations imported by using in separate scopes may shadow each other.
    {
        using Pt.{ 1, 2 };

        {
            using Pt.{ 3, 4 };
            assert(x == 3, "the inner using wins");
        }

        assert(x == 1, "the outer using is back");
    }

    // Imports.
    assert(join("a", "b") == "ab", "using,only brings in the listed name");
    assert(Joined.contains("hello", "ell"), "the alias keeps all names");
    assert(has_text("hello", "ell") && Renamed.contains("hello", "ell"), "using,map renames a name and keeps the alias");
    assert(!#exists(starts_with) && Renamed.starts_with("ab", "a"), "using,map rejects a name by returning an empty string");
    assert(cos(0.0) == 1.0 && Trig.sin(0.0) == 0.0 && !#exists(sin), "using,except hides the listed name and keeps the others");

    print("ok\n");
}
