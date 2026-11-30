# Structs, enums and unions

Numbers and strings only go so far. A game has players with a name, a position and health; a parser has tokens of several kinds. This chapter groups values into structs, names a fixed set of choices with enums, and shows unions, which store one of several types in the same place.

## Structs

A struct is a type made of named members. Each member is declared like a variable, and a member with a value after `=` starts with it:

```jai
#import "Basic";

Player :: struct {
    name: string;
    x, y: float;
    health := 100;
}

main :: () {
    hero: Player;
    hero.name = "Ada";
    hero.x = 3;

    print("%\n", hero);
    print("% is at (%, %) with % health\n", hero.name, hero.x, hero.y, hero.health);
}
```

`hero: Player;` makes a `Player` with every member at its starting value: the empty string, zeros, and `100` for `health`. `print` shows a struct's members in order between braces.

A struct literal sets members by name. `.{ ... }` takes its type from where it goes, so the type name can usually be left out:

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
    a := Player.{ name = "Ada", health = 80 };
    b := spawn("Grace");
    print("%\n%\n", a, b);
}
```

Members not named keep their starting values, so `b.health` is `100`.

Assigning a struct copies it. Changing the copy leaves the original alone:

```jai
#import "Basic";

Point :: struct {
    x, y: int;
}

main :: () {
    a := Point.{ 1, 2 };
    b := a;
    b.x = 99;
    print("a = %, b = %\n", a, b);
}
```

`Point.{ 1, 2 }` sets members by position, which suits small structs.

## Procedures on structs

Jai has no methods. A procedure that works on a struct takes it as a parameter, and to change it, takes its address: `*Player` is a pointer to a `Player`, and `*hero` is the address of `hero`. Pointers get their own section in [Memory and allocators](memory.md); here they only let a procedure change the caller's struct.

```jai
#import "Basic";

Player :: struct {
    name: string;
    x, y: float;
    health := 100;
}

move :: (player: *Player, dx: float, dy: float) {
    player.x += dx;
    player.y += dy;
}

take_hit :: (player: *Player, damage: int) -> alive: bool {
    player.health -= damage;
    return player.health > 0;
}

main :: () {
    hero := Player.{ name = "Ada" };
    move(*hero, 2, 1);
    alive := take_hit(*hero, 30);
    print("%, alive: %\n", hero, alive);
}
```

`player.x` works on a pointer the same as on a struct: the `.` follows the pointer.

## using

`using` on a member pulls that member's own members into the struct, so an `Entity` inside a `Player` can be reached without spelling the path:

```jai
#import "Basic";

Entity :: struct {
    x, y: float;
}

Player :: struct {
    using entity: Entity;
    name: string;
}

main :: () {
    p: Player;
    p.x = 5; // the same as p.entity.x = 5
    p.name = "Ada";
    print("% at %, %\n", p.name, p.entity.x, p.y);
}
```

`using` works on parameters and local variables too; [using](../language/using.md) has the details.

## Enums

An enum is a type with a fixed set of named values. Inside a context that knows the enum, a value can be written with a leading dot:

```jai
#import "Basic";

Direction :: enum {
    NORTH;
    EAST;
    SOUTH;
    WEST;
}

turn_right :: (d: Direction) -> Direction {
    if d == .WEST return .NORTH;
    return cast(Direction) (cast(int) d + 1);
}

main :: () {
    d := Direction.SOUTH;

    for 1..3 {
        d = turn_right(d);
        print("% (%)\n", d, cast(int) d);
    }
}
```

Values count up from zero unless given: `OK :: 200;` inside an enum sets that value, and the next one continues from it. `enum u8 { ... }` stores the enum in one byte.

The `if ==` switch from [Control flow](control-flow.md) pairs well with enums. Marking it `#complete` makes the compiler check that every value has a case, so adding a value later points you at every switch that needs it:

```jai compile_fail
#import "Basic";

Direction :: enum {
    NORTH;
    EAST;
    SOUTH;
    WEST;
}

arrow :: (d: Direction) -> string {
    if #complete d == {
        case .NORTH; return "^";
        case .EAST; return ">";
        case .SOUTH; return "v";
    }

    return "?";
}

main :: () {
    print("%\n", arrow(.WEST));
}
```

Add `case .WEST; return "<";` and it compiles.

## Flags

`enum_flags` gives each value its own bit, so a variable can hold any combination. `|` adds flags, `&` tests them, and `print` lists the ones that are set:

```jai
#import "Basic";

Access :: enum_flags {
    READ;
    WRITE;
    EXECUTE;
}

main :: () {
    mode := Access.READ | .WRITE;

    print("%\n", mode);

    if mode & .WRITE print("can write\n");
    if !(mode & .EXECUTE) print("cannot run\n");

    mode &= ~Access.WRITE;
    print("now %\n", mode);
}
```

## Unions

A union stores one of its members at a time, all in the same memory. It is as big as its biggest member. Nothing records which member was written last, so a union usually sits next to an enum that says so:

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
    a: Token;
    a.kind = .NUMBER;
    a.number = 42;

    b: Token;
    b.kind = .NAME;
    b.name = "width";

    show(a);
    show(b);
}
```

The `union { ... }` inside the struct has no name, so its members are reached directly as `t.number` and `t.name`. Reading the member that was not written last reads the other member's bytes; `jacket lint` can flag such reads ([union_read](../reference/lint-rules.md)). For a checked choice of types, see [Extensions/Variant](../extensions/variant.md).

The references have every detail: [structs](../language/structs.md), [enums](../language/enums.md) and [unions](../language/unions.md).
