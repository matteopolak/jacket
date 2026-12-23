// Checks the rules of docs/spec/procedures/default-arguments.md.
#import "Basic";

Entity_Manager :: struct {
    count: int;
}

Vector3 :: struct {
    x, y, z: float;
}

Entity :: struct {
    id: int;
}

// A default follows `=` after the type, or is written with `:=` and no type.
start_dumping :: (only_newer: bool, level_names: *[..] string = null) -> int {
    if level_names return level_names.count;
    return cast(int) only_newer;
}

divert :: (manager: *Entity_Manager, pos: Vector3, diverter: *Entity = null, restart := false) -> int {
    return cast(int) restart + ifx diverter then 10 else 0;
}

// Optional arguments: an omitted trailing argument takes its own declared value.
describe :: (a: int, b := 2, c := "three", d: float = 4) -> string {
    return tprint("%/%/%/%", a, b, c, d);
}

// Named arguments can follow variadic arguments.
sum_with :: (scale: int, values: ..int, offset := 0) -> int {
    total := 0;
    for values total += it;
    return total * scale + offset;
}

// Argument mapping is decided per overload.
pick :: (first: int, second := 1) -> string {
    return "int";
}

pick :: (first: string, flag := false) -> string {
    return "string";
}

// Struct parameter defaults.
Has_One_Default_One_Param :: struct($A: int, $B := 7) {
    sum :: A + B;
}

default_count :: 3;
default_source := 5;

// A default is evaluated at each call that omits the argument.
read_source :: (n := default_source) -> int {
    return n;
}

Margin :: struct {
    left := 1;
    right := 2;
}

margin_width :: (margin: Margin = Margin.{ 5, 6 }) -> int {
    return margin.left + margin.right;
}

main :: () {
    // A constant struct literal can be a default argument.
    assert(margin_width() == 11 && margin_width(.{ 1, 1 }) == 2);

    // Default parameter values.
    names: [..] string;

    array_add(*names, "a");
    assert(start_dumping(true) == 1 && start_dumping(false) == 0 && start_dumping(true, *names) == 1);
    manager: Entity_Manager;

    assert(divert(*manager, .{}) == 0 && divert(*manager, .{}, restart = true) == 1);
    entity: Entity;

    assert(divert(*manager, .{}, *entity) == 10 && divert(*manager, .{}, *entity, true) == 11);

    // Optional arguments: a given value is used and an omitted one takes the declared default.
    assert(describe(1) == "1/2/three/4");
    assert(describe(1, 9) == "1/9/three/4");
    assert(describe(1, 9, "x") == "1/9/x/4");
    assert(describe(1, 9, "x", 0.5) == "1/9/x/0.5");

    // Named arguments: in any order, and once one is named every later one is named.
    assert(describe(c = "z", a = 5) == "5/2/z/4");
    assert(describe(5, d = 1, b = 0) == "5/0/three/1");
    // A positional argument after a named one fills the parameter after it.
    assert(describe(1, b = 9, "x") == "1/9/x/4");

    // Named arguments after variadic arguments.
    assert(sum_with(2, 1, 2, 3) == 12);
    assert(sum_with(2, 1, 2, 3, offset = 100) == 112);
    assert(sum_with(scale = 3) == 0);

    // Overloads: each overload maps the arguments by its own parameters.
    assert(pick(1) == "int" && pick("a") == "string" && pick(1, second = 5) == "int" && pick("a", flag = true) == "string");

    // Struct parameter defaults: an argument replaces the default and an omitted one takes it.
    explicit: Has_One_Default_One_Param(5, 1);
    omitted: Has_One_Default_One_Param(5);

    assert(Has_One_Default_One_Param(5, 1).sum == 6 && Has_One_Default_One_Param(5).sum == 12);
    assert(type_of(explicit) != type_of(omitted));
    assert(type_of(omitted) == Has_One_Default_One_Param(5, 7));

    // A named constant is accepted as a default.
    use_constant :: (n := default_count) -> int {
        return n;
    }

    assert(use_constant() == 3 && use_constant(4) == 4);

    // A default is not frozen at the declaration: it reads the variable at the call.
    assert(read_source() == 5);
    default_source = 8;
    assert(read_source() == 8 && read_source(1) == 1);
}
