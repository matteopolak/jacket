// Conformance for docs/spec/structs/struct-members.md.
#import "Basic";

// Declaration: a member is a name, a colon and a type; members may be structs.
Vector2 :: struct {
    x: float;
    y: float;
}

Piece :: struct {
    position: Vector2;
    first_move := true;
    // Default values: a member's default is written with `:=`.
    rank: int = 3;
}

// Struct body assignment: a statement in the body overrides the member's default.
Overridden :: struct {
    level := 1;
    level = 5;
}

// Constant members take no storage in instances.
Sized :: struct {
    LIMIT :: 40;
    NAME :: "sized";
    value: s32;
}

All_Constants :: struct {
    A :: 1;
    B :: 2;
}

// Memory layout: members follow their declaration order; zero-size members take no bytes.
Ordered :: struct {
    a: u8;
    b: u8;
    nothing: [0] u8;
    c: u8;
}

// Members can share storage with an earlier one through `#overlay`.
Shared :: struct {
    whole: u32;
    #overlay(whole) low: u16;
}

// Member access: subscripting binds to the member first.
Table :: struct {
    cells: [4] int;
    count: int;
}

// Pointers to structs: structs may point to each other before either is complete.
Parent :: struct {
    name: string;
    child: *Child;
}

Child :: struct {
    id: int;
    parent: *Parent;
}

describe :: (p: *Parent) -> int {
    return p.child.id;
}

// Using: the fields of a substruct are available through the enclosing struct.
Base :: struct {
    id: int = 7;
    tag: u8;
}

Derived :: struct {
    using base: Base;
    extra: int;
}

// At top level, `using` on a struct instance places its members into that scope.
Settings :: struct {
    volume: int = 5;
}

using settings: Settings;

read_volume :: () -> int {
    return volume;
}

main :: () {
    // Declaration.
    piece: Piece;
    piece.position.x = 1.5;
    assert(piece.position.x == 1.5 && piece.position.y == 0, "a member of struct type");

    // Default values.
    assert(piece.first_move && piece.rank == 3, "member defaults");
    q := Piece.{ first_move = false };

    assert(!q.first_move && q.rank == 3, "a literal overrides one default and keeps the rest");

    // Struct body assignment.
    ov: Overridden;

    assert(ov.level == 5, "an assignment in the struct body overrides the default");

    // Constant members.
    assert(Sized.LIMIT == 40 && Sized.NAME == "sized", "constant members are reached through the type");
    assert(size_of(Sized) == 4, "constant members take no storage");
    assert(All_Constants.A + All_Constants.B == 3, "a struct of only constants is accepted");
    #assert type_of(Piece.rank) == int;
    #assert #exists(Piece.rank);
    sz: Sized;

    assert(sz.LIMIT == 40, "a constant is also reachable through an instance");

    // Memory layout.
    info := type_info(Ordered);

    assert(info.members[0].offset_in_bytes == 0 && info.members[1].offset_in_bytes == 1, "declaration order");
    assert(info.members[3].offset_in_bytes == info.members[2].offset_in_bytes, "a zero-size member takes no bytes");
    assert(size_of(Ordered) == 3 && size_of([0] u8) == 0, "zero-size members add nothing to the size");

    // #overlay shares storage.
    sh: Shared;
    sh.whole = 0x0001_0002;

    assert(size_of(Shared) == 4 && sh.low == 2, "an overlaid member starts at the same offset");

    // Member access through a pointer or directly; the pointer is dereferenced automatically.
    t: Table;
    index := 2;
    t.cells[index] = 9;
    pt := *t;

    assert(pt.cells[2] == 9 && t.cells[2] == 9, "subscript applies to the array member, directly and through a pointer");
    pt.count = 4;
    assert(t.count == 4, "write through a pointer");
    pp := *pt;

    assert((pp.*).count == 4, "double indirection through an explicit dereference");

    // Iterating over the fields of a struct.
    names: [..] string;
    for type_info(Table).members array_add(*names, it.name);

    assert(names.count == 2 && names[0] == "cells" && names[1] == "count", "fields are iterable");
    assert(type_info(Table).members[1].name == "count", "a member is reached by its index in the type information");

    // Pointers to structs.
    c := Child.{ id = 11 };
    p := Parent.{ name = "p", child = *c };

    c.parent = *p;
    assert(describe(*p) == 11 && c.parent.child.parent.name == "p", "mutually pointing structs");

    // Using.
    d: Derived;

    assert(d.id == 7 && d.base.id == 7, "promoted member by short name and by full path");
    d.tag = 2;
    assert(d.base.tag == 2, "writes through the promoted name");
    assert(size_of(Derived) == 24, "using keeps the substruct inline");

    // Top-level using of a struct instance.
    assert(volume == 5 && read_volume() == 5, "members of a top-level using are globals");
    volume = 8;
    assert(settings.volume == 8 && read_volume() == 8, "writes reach the same variable");

    print("ok\n");
}
