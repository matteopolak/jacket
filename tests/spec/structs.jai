// Conformance for docs/spec/structs/structs.md.
#import "Basic";
#import "String";

// Identity across modules: two files each declare a struct named `Shape`.
First :: #import,file "support/structs-shape-a.jai";
Second :: #import,file "support/structs-shape-b.jai";

// Declaration: a semicolon after the declaration is accepted; compile-time arguments.
Plain :: struct {
    x: int;
};

Pair :: struct(T: Type) {
    a: T;
    b: T;
}

// Members: several names in one declaration.
Many :: struct {
    a, b, c: s32;
    d: float64;
}

// A struct holds data; a procedure declared in its body is a constant of the struct's scope, not a method.
Counter :: struct {
    n: int;
    double :: (x: int) -> int {
        return x * 2;
    }
}

Slide :: struct {
    id: int;
}

Slideshow :: struct {
    slides: [] *Slide;
}

// Nested and recursive structs: a pointer to the struct's own type is allowed.
Node :: struct {
    value: int;
    next: *Node;
    inner: Plain;
}

// Default values and initializers: inferred member initializers; nested initialization.
Defaults :: struct {
    sleep_countdown := -1.0;
    count: int = 4;
    nested: Nested_Defaults;
}

Nested_Defaults :: struct {
    flag := true;
    n := 9;
}

// Identity: two declarations with the same members are different types.
Left :: struct {
    v: int;
}

Right :: struct {
    v: int;
}

// Anonymous structs.
Holder :: struct {
    inside: struct {
        p: int;
        q: int;
    };
    using struct {
        r: int;
        s: int;
    };
}

// Scope and body: a top-level name works inside; members refer to each other freely.
LIMIT :: 12;

Scoped :: struct {
    cap: int = LIMIT;
    twice: int = later_default * 2;
    later_default :: 5;
}

// Statements in a struct body: assignment to a member, a static if, an assert.
Body_Base :: struct {
    k: int = 1;
    m: int = 2;
}

Body :: struct {
    using base: Body_Base;
    m = 30;
    #if true {
        extra: int = 8;
    } else {
        missing: int;
    }
    #assert size_of(int) == 8;
}

// `#if ==` chooses members too.
CHOICE :: 2;

Switched :: struct {
    #if CHOICE == {
        case 1;
            one: int;
        case 2;
            two: int = 2;
    }
}

// Instances of a polymorphic struct are cached per argument value.
Holder_Of :: struct(T: Type, N: int) {
    items: [N] T;
}

// Empty structs are allowed.
Empty :: struct {}

// Type information lists a struct's members and its constant members.
Informed :: struct {
    first: u8;
    second: float32;
    LIMIT :: 5;
}

main :: () {
    switched: Switched;

    assert(switched.two == 2);

    // Declaration.
    pl: Plain;
    pl.x = 3;
    pr := Pair(string).{ "l", "r" };

    assert(pl.x == 3 && pr.a == "l" && pr.b == "r", "declaration and compile-time arguments");
    assert(Pair(int) == Pair(s64) && Pair(int) != Pair(float), "instantiations are per argument");

    // Members.
    m: Many;
    m.a = 1;
    m.b = 2;
    m.c = 3;
    assert(m.a + m.b + m.c == 6 && size_of(Many) == 24, "several names in one declaration");

    s1 := Slide.{ 1 };
    s2 := Slide.{ 2 };
    slides: [2] *Slide = .[*s1, *s2];
    show: Slideshow;
    show.slides = slides;
    assert(show.slides.count == 2 && show.slides[1].id == 2, "array of pointers member");

    assert(Counter.double(4) == 8 && size_of(Counter) == 8, "a procedure in a struct body is not a method and takes no storage");

    // Pointers to structs: dereference gives the struct value.
    ptr := *pl;

    assert(ptr.x == 3 && ptr.*.x == 3, "pointer to struct");
    copy := ptr.*;
    copy.x = 4;
    assert(pl.x == 3 && copy.x == 4, "dereference yields a copy");

    // Nested and recursive structs.
    a := Node.{ value = 1 };
    b := Node.{ value = 2, next = *a };
    b.inner.x = 5;
    assert(b.next.value == 1 && b.next.next == null && b.inner.x == 5, "pointer to the own type, nested member");

    // Default values and initializers.
    d: Defaults;

    assert(d.sleep_countdown == -1.0 && d.count == 4, "member defaults");
    assert(d.nested.flag && d.nested.n == 9, "nested structs are initialized too");

    // Struct values: a positional literal.
    p := Plain.{ 1 + 2 };
    q: Plain = .{ p.x * 2 };

    assert(p.x == 3 && q.x == 6, "positional literals");

    // Identity.
    assert(Left != Right && Plain == Plain, "distinct declarations are distinct types");
    assert(First.Shape != Second.Shape, "equal names and members in different modules are different types");
    assert(type_info(Left) != type_info(Right), "distinct type info");
    assert(size_of(Left) == size_of(Right), "same layout");

    // Anonymous structs.
    h: Holder;
    h.inside.p = 1;
    h.inside.q = 2;
    h.r = 3;
    h.s = 4;
    assert(h.inside.p + h.inside.q + h.r + h.s == 10, "anonymous member struct and using struct");
    assert(h.r == 3 && size_of(Holder) == 32, "using struct names are reachable directly");

    anon: struct {
        u: int;
        w: float;
    };

    anon.u = 5;
    assert(anon.u == 5 && size_of(type_of(anon)) == 16, "a variable of an anonymous struct type");
    same := anon;

    assert(type_of(same) == type_of(anon) && same.u == 5, "the type of an unnamed struct is inferred");
    assert(size_of(struct {
        a: int;
        b: s8;
    }) == 16, "a struct type written where no declaration holds it");

    // Struct scope and body.
    sc: Scoped;

    assert(sc.cap == 12 && sc.twice == 10 && Scoped.later_default == 5, "top-level names and unordered members");

    // Statements in a struct body.
    bd: Body;

    assert(bd.k == 1 && bd.m == 30 && bd.extra == 8, "member assignment and static if in a struct body");

    // Compile-time arguments: instances are cached per argument value, and print under their reflected name.
    assert(Holder_Of(int, 2) == Holder_Of(s64, 2) && Holder_Of(int, 2) != Holder_Of(int, 3), "instances per argument value");
    assert(contains(tprint("%", Holder_Of(int, 3)), type_info(Holder_Of(int, 3)).name), "printing an instance");

    // Empty structs.
    e: Empty;

    assert(size_of(Empty) == 0 || size_of(Empty) == 1, "empty struct");

    // Type information.
    info := type_info(Informed);

    assert(info.type == .STRUCT && info.members.count == 3, "type info lists members and constants");
    assert(info.members[0].name == "first" && info.members[1].name == "second", "member names");
    assert(info.members[1].type == type_info(float32), "member types");
    assert(info.members[2].name == "LIMIT" && (info.members[2].flags & .CONSTANT) != 0, "a constant member is listed and flagged");
    assert((info.members[0].flags & .CONSTANT) == 0, "an instance member is not flagged constant");

    print("ok\n");
}
