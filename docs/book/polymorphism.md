# Polymorphism

Adding functions to the calculator, so that a line can say `max($1, $2, width) * 2.5`, raises a small problem of duplication. Variables are a table of names with numbers attached, searched by name. Functions are a table of names with procedures attached, also searched by name. The two searches would be identical apart from their types.

## Type parameters

Writing `$T` in place of a type makes a procedure polymorphic. The `$` marks the spot where `T` is worked out from the argument, and every other mention of `T`, in the signature or the body, refers to what was found there:

```jai
#import "Basic";

largest :: (values: [] $T) -> T {
    best := values[0];
    for values if it > best best = it;

    return best;
}

halved :: (values: [$N] float64) -> [N] float64 {
    result: [N] float64;
    for values result[it_index] = it / 2;

    return result;
}

main :: () {
    print("% %\n", largest(int.[3, 9, 2]), largest(float.[0.5, 0.25]));
    print("%\n", halved(float64.[2, 3, 5]));
}
```

The compiler produces a separate version of `largest` for each `T` it meets, and type checks each one as if you had written it out. A parameter doesn't have to stand for a type, either: in `halved`, `$N` picks up the length of the array, which can then be used wherever a constant could.

Because the body is checked per type, a polymorphic procedure demands whatever it happens to use. A lookup that reads `it.name` works for any struct with such a member, and fails to compile for anything else, with the error pointing inside the body:

```jai compile_fail
#import "Basic";

find :: (table: [] $T, name: string) -> entry: T, found: bool {
    for table if it.name == name return it, true;
    return .{}, false;
}

main :: () {
    print("%\n", find(int.[1, 2, 3], "two"));
}
```

## Polymorphic structs

The calculator can be more precise than "anything with a `name`". A struct can take parameters too, so one declaration describes an entry holding any type of value, and `Variable` and `Function` are two uses of it:

```jai program=calculator/polymorphism.jai
// An entry of a table that is searched by name.
Named :: struct(T: Type) {
    name: string;
    value: T;
}

Builtin :: #type (args: [] float64) -> float64;

Variable :: Named(float64);
Function :: Named(Builtin);
```

Now the lookup can say in its signature what it accepts, and pick out `T` from inside the parameter's type, so that it returns the value itself:

```jai program=calculator/polymorphism.jai
find :: (table: [] Named($T), name: string) -> value: T, found: bool {
    for table if it.name == name return it.value, true;
    return .{}, false;
}
```

`find(p.variables, ...)` gives back a `float64` and `find(FUNCTIONS, ...)` a procedure that can be stored in a node and called later.

```jai program=calculator/polymorphism.jai
// name(argument, ...)
read_call :: (p: *Parser) -> *Node {
    name := next(p).text;
    function, found := find(FUNCTIONS, name);

    if !found return fail(p, "unknown function");
```

The parameters of a struct can be values as well as types, as in `Ring :: struct(T: Type, N: int)` with an `items: [N] T` inside, and a procedure can take them apart again with `ring: *Ring($T, $N)`.

### Instantiating from computed values

> [!SPECULATIVE]

Struct arguments are normally written out as constants. Code running at compile time can also build an instance from values it has computed, with `#dynamic_specialize`, and equal values give the same type. (`#run`, which calls a procedure during compilation, gets [a chapter of its own](compile-time.md).)

```jai
#import "Basic";

Board :: struct(side: int) {
    cells: [side * side] u8;
}

board_for :: (players: int) -> Type #compile_time {
    return #dynamic_specialize Board(side = players + 2);
}

Duel :: #run board_for(2);
Party :: #run board_for(6);

main :: () {
    print("% and % cells\n", size_of(Duel), size_of(Party));
    print("%\n", Duel == Board(4));
}
```

## Constraining a type

When a procedure only makes sense for some types, it's friendlier to say so than to let the body fail. A `#modify` block sits between the signature and the body, runs at compile time with the proposed types, and can reject them with a message:

```jai compile_fail
#import "Basic";

sum :: (a: $T, b: T) -> T
#modify {
    info := cast(*Type_Info) T;
    if info.type == .INTEGER || info.type == .FLOAT return true;
    return false, "sum only takes numbers";
}
{
    return a + b;
}

main :: () {
    print("%\n", sum("12", "30"));
}
```

It could also change `T` before accepting it, to widen every integer to `int`, say. What `info` points at is the subject of [a later chapter](type-info.md).

## Requiring a base struct

`Number_Node`, `Binary_Node` and the new `Call_Node` all begin with a `Node`, and each needs allocating, filling in and marking with its kind. That used to take a procedure per node type. Each type now records its own kind as a constant inside the struct:

```jai program=calculator/polymorphism.jai
Call_Node :: struct {
    KIND :: Node_Kind.CALL;
    using #as base: Node;
    name: string;
    function: Builtin;
    args: [] *Node;
}
```

`$T/Node` accepts any type that is a `Node` in this sense, and since `T` is a type the compiler knows, `New(T)` and `T.KIND` work on it:

```jai program=calculator/polymorphism.jai
// Copies `value` into a new node and fills in its kind.
make :: (value: $T/Node) -> *Node {
    node := New(T);
    node.* = value;
    node.kind = T.KIND;
    return node;
}
```

A struct literal then does the rest at each call, as in `make(Binary_Node.{ op = .POWER, left = left, right = right })`, and the kind can no longer be set to something that disagrees with the type.

## Constant arguments and baking

`$` can also go on a parameter's name. `$n: int` requires the argument to be a constant, and `$$n: int` accepts either, giving constants their own version of the procedure, in which `is_constant(n)` is true. An `#if`, which is an `if` decided during compilation, can then pick a body:

```jai
#import "Basic";

power :: (base: int, $$exponent: int) -> int {
    #if is_constant(exponent) && exponent == 2 {
        return base * base;
    } else {
        result := 1;
        for 1..exponent result *= base;
        return result;
    }
}

main :: () {
    n := 10;
    print("% %\n", power(7, 2), power(2, n));
}
```

A related tool fixes arguments from the outside. `#bake_arguments` makes a new procedure out of an existing one with some of its parameters filled in:

```jai
#import "Basic";

clamp_between :: (x: int, low: int, high: int) -> int {
    if x < low return low;
    if x > high return high;
    return x;
}

percent :: #bake_arguments clamp_between(low = 0, high = 100);

main :: () {
    print("% % %\n", percent(-5), percent(42), percent(300));
}
```

The reference section on [polymorphism](../spec/polymorphism/polymorphism.md) goes through how `$` is solved in harder cases, and through `#bake_constants`.
