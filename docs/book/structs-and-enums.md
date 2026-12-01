# Structs, enums and unions

A Jai struct is plain data with no methods, constructors or destructors. Instead of inheritance it has `using`, which pulls one struct's members into another, and `#as`, which lets the outer struct pass where the inner one is expected. Enums can be flags, unions can overlap members inside a struct, and `#type,distinct` makes a new type out of an existing one.

## Structs and literals

Members are declared like variables, and a member with a value starts with it. `.{ ... }` is a struct literal; it takes its type from where it goes, so the type name is often left out. Members a literal does not name keep their starting values:

```jai
#import "Basic";

Player :: struct {
    name: string;
    x, y: float;
    health := 100;
}

spawn :: (name: string) -> Player {
    return .{ name = name, x = 10, y = 20 };
}

main :: () {
    hero: Player; // every member at its starting value
    a := Player.{ name = "Ada", health = 80 };
    b := spawn("Grace");
    c := b; // assignment copies the whole struct
    c.health = 1;

    print("%\n%\n%\n%\n", hero, a, b, c);
}
```

A procedure that works on a struct takes it as a parameter, and takes a pointer (`*Player`) to change it. `.` reaches members through a pointer as well, so there is no `->`:

```jai
#import "Basic";

Player :: struct {
    name: string;
    health := 100;
}

take_hit :: (player: *Player, damage: int) -> alive: bool {
    player.health -= damage;
    return player.health > 0;
}

main :: () {
    hero := Player.{ name = "Ada" };
    alive := take_hit(*hero, 30);
    print("%, alive: %\n", hero, alive);
}
```

`*hero` is the address of `hero`, and `*Player` is the type of a pointer to a `Player`. [The context and allocators](memory.md) covers pointers and allocation.

## using and #as

`using` on a member makes that member's own members reachable directly. Add `#as` and the outer struct also converts to the member's type, so a `Monster` passes wherever an `Entity` or `*Entity` is expected. That gives the code reuse of a base class with no virtual calls and no hidden fields:

```jai
#import "Basic";

Entity :: struct {
    name: string;
    x, y: float;
}

Monster :: struct {
    using #as base: Entity;
    damage := 5;
}

move :: (e: *Entity, dx: float) {
    e.x += dx;
}

describe :: (using e: Entity) {
    print("% at (%, %)\n", name, x, y);
}

main :: () {
    orc: Monster;
    orc.name = "orc"; // the same as orc.base.name
    move(*orc, 2);
    describe(orc);
    print("%\n", orc);
}
```

`using` works on parameters too: `describe` reads `name`, `x` and `y` without writing `e.` in front. It also works on local variables (`using hero;`) and on enum values.

Without `#as`, passing a `Monster` to `describe` is an error, because `using` alone only changes how names are found, not which types convert.

## Enums and flags

An enum is a set of named integer values. Where the expected enum type is known, a value is written with a leading dot. `print` shows the name, `cast(int)` the number:

```jai
#import "Basic";

Direction :: enum u8 {
    NORTH;
    EAST;
    SOUTH;
    WEST;
}

Access :: enum_flags {
    READ;
    WRITE;
    EXECUTE;
}

main :: () {
    d: Direction = .SOUTH;
    print("% is % and the enum takes % byte\n", d, cast(int) d, size_of(Direction));

    mode := Access.READ | .WRITE;
    print("%\n", mode);
    if mode & .WRITE print("can write\n");
    mode &= ~Access.WRITE;
    print("now %\n", mode);
}
```

Values count up from zero unless one is given (`OK :: 200;` inside the enum), and `enum u8` picks the storage type. `enum_flags` gives each value its own bit. A switch over an enum can be checked for completeness with `#complete` ([Switches, loops and defer](control-flow.md)).

## Unions and overlapping members

A union stores one of its members at a time, all at the same address. A union does not record which member was written last, so it usually sits in a struct next to an enum that does. A `union` with no name inside a struct has its members reached directly:

```jai
#import "Basic";

Token :: struct {
    kind: enum {
        NUMBER;
        NAME;
    };
    union {
        number: int;
        name: string;
    }
}

show :: (t: Token) {
    if t.kind == .NUMBER print("number %\n", t.number);
    else print("name %\n", t.name);
}

main :: () {
    a := Token.{ kind = .NUMBER, number = 42 };
    b := Token.{ kind = .NAME, name = "width" };
    show(a);
    show(b);
    print("a Token takes % bytes\n", size_of(Token));
}
```

`#overlay(member)` puts one member on top of another in an ordinary struct, without a union around it. Here four bytes can be read as one `u32`:

```jai
#import "Basic";

Color :: struct {
    r, g, b, a: u8;
    #overlay(r) packed: u32;
}

main :: () {
    c := Color.{ r = 0x11, g = 0x22, b = 0x33, a = 0x44 };
    print("% bytes, packed = 0x%\n", size_of(Color), formatInt(c.packed, base = 16));
}
```

The struct stays four bytes, and `packed` reads `r`, `g`, `b` and `a` together (in little-endian order). `#place member;` is the older spelling, which jaic reports as deprecated. `jacket lint` flags reading a union member other than the one written last ([union_read](../reference/lint-rules.md)), and [Extensions/Variant](../extensions/variant.md) is a checked alternative.

## Distinct types

`#type,distinct T` makes a new type with `T`'s representation that does not mix with `T` or with other distinct types of it. Two kinds of length can then never be added by mistake:

```jai compile_fail
#import "Basic";

Meters :: #type,distinct float;
Feet :: #type,distinct float;

main :: () {
    runway: Meters = 1200;
    climb: Feet = 300;
    print("%\n", runway + climb);
}
```

A `cast(Meters)` converts on purpose. `#type,isa T` is the looser variant: a value of the new type converts to `T` on its own.

The references have every detail: [structs](../language/structs.md), [using](../language/using.md), [enums](../language/enums.md) and [unions](../language/unions.md).
