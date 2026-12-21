# Polymorphism

The calculator is getting functions: `max(width, height)`, `min`, `abs`. A function is looked up by name, like a variable, so the parser needs a second table and a second copy of the lookup loop `parse_primary` has for variables. A call is a third kind of node, and each kind repeats the same steps: `New`, set the kind, fill in the members. Both are the same code for different types, which Jai lets you write once.

A `$` marks a parameter whose value the compiler fixes at each call, and the compiler writes a copy of the procedure for each set of values it sees. Constraints are a base struct to match, or Jai code that runs while compiling.

## Polymorphic procedures

A `$` before a name in a parameter list declares a type variable. `$T` takes its value from the argument, and every other `T` in the header must then match. Variables and functions are both tables of entries with a `name`; `FUNCTIONS` is a constant table of procedures:

```jai program=calculator/polymorphism-1.jai
Builtin :: #type (args: [] int) -> int;

Variable :: struct {
    name: string;
    value: int;
}

Function :: struct {
    name: string;
    value: Builtin;
}

FUNCTIONS :: Function.[
    .{ "max", builtin_max },
    .{ "min", builtin_min },
    .{ "abs", builtin_abs },
];
```

One `find` serves both tables, because all it needs from an entry is a `name`:

```jai program=calculator/polymorphism-1.jai
find :: (table: [] $T, name: string) -> entry: T, found: bool {
    for table if it.name == name return it, true;
    return .{}, false;
}
```

`parse_primary` calls it with the variables, and the new `parse_call` with `FUNCTIONS`.

Each call makes its own copy of `find`, called a polymorph: one where `T` is `Variable`, one for `Function`. Each copy is checked and compiled like hand-written code, so there is no cost at run time for the generality.

A type the body does not work for fails to compile, at the line that does not fit. A note at the call shows which type the polymorph was made for:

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

## Constraints

The error above points inside `find`, at `it.name`, and its note points at the call that set `T` to `s64`. `#modify` runs before a polymorph is made and can reject a type with a message of its own, at the call. It is ordinary Jai that returns whether the type is accepted:

```jai compile_fail
#import "Basic";

find :: (table: [] $T, name: string) -> entry: T, found: bool
#modify {
    info := cast(*Type_Info) T;
    if info.type != .STRUCT return false, "find needs a struct with a `name`";
    for (cast(*Type_Info_Struct) info).members if it.name == "name" return true;
    return false, "find needs a struct with a `name`";
}

{
    for table if it.name == name return it, true;
    return .{}, false;
}

main :: () {
    print("%\n", find(int.[1, 2, 3], "two"));
}
```

The `Type_Info` it reads is how a program looks at types, the subject of [Type info and generated code](type-info.md).

## Polymorphic structs

A struct can take parameters too, which states the constraint in the type instead of checking it. A `Named(T)` is a name with a value of any type, so variables are `Named(int)`, functions are `Named(Builtin)`, and `find` takes a `[] Named($T)` and returns the `T`:

```jai program=calculator/polymorphism.jai
// One entry of a table looked up by name.
Named :: struct(T: Type) {
    name: string;
    value: T;
}

Builtin :: #type (args: [] int) -> int;

Variable :: Named(int);
Function :: Named(Builtin);

FUNCTIONS :: Function.[
    .{ "max", builtin_max },
    .{ "min", builtin_min },
    .{ "abs", builtin_abs },
];

find :: (table: [] Named($T), name: string) -> value: T, found: bool {
    for table if it.name == name return it.value, true;
    return .{}, false;
}
```

`Named(int)` is a type of its own, made from the struct with that parameter. A table of anything without the `Named` shape cannot be passed at all.

### Choosing the parameter at compile time

> [!SPECULATIVE]

Code that runs during compilation can make a polymorphic struct from values it computes. `#dynamic_specialize` instantiates the struct as if its arguments had been written as constants, and equal values give the same type:

```jai
#import "Basic";

Buffer :: struct(size: int) {
    data: [size] u8;
}

// Runs during compilation, so `n` is a value, not a constant.
buffer_type :: (n: int) -> Type #compile_time {
    return #dynamic_specialize Buffer(size = n * 8);
}

A :: #run buffer_type(2);
B :: #run buffer_type(2);
C :: #run buffer_type(3);

main :: () {
    print("% bytes, % bytes\n", size_of(A), size_of(C));
    print("same type: %\n", A == B);
}
```

It needs a polymorphic struct: naming a procedure is an error.

## Types as values

A type is a value of type `Type`. A parameter `$T: Type` takes a type itself, which is how `New(Number_Node)` knows what to make. A struct can hold constants as well as members, so each node type can say which kind it is. A name followed by `(` is a call, a third kind of node with its function and its arguments:

```jai program=calculator/polymorphism.jai
Node_Kind :: enum {
    NUMBER;
    BINARY;
    CALL;
}

Node :: struct {
    kind: Node_Kind;
}

Number_Node :: struct {
    KIND :: Node_Kind.NUMBER;
    using #as base: Node;
    value: int;
}

Binary_Node :: struct {
    KIND :: Node_Kind.BINARY;
    using #as base: Node;
    op: Operator;
    left, right: *Node;
}

Call_Node :: struct {
    KIND :: Node_Kind.CALL;
    using #as base: Node;
    name: string;
    function: Builtin;
    args: [] *Node;
}
```

`KIND` is a constant, so it takes no space in a node. `$` also works on values that must be known while compiling. `$N: int` makes a constant parameter, and a fixed array's size can depend on it.

## Restricting to a base struct

`$T/Node` accepts `Node` or any struct that has a `Node` as an `#as` member ([Structs, enums and unions](structs-and-enums.md)). Inside the procedure the members of `Node` are available, and `T` is still the caller's own type, so the procedure can return it. `make` takes a whole node as a struct literal and returns a pointer to a copy:

```jai program=calculator/polymorphism.jai
// A copy of `value` in a new node, with its kind filled in.
make :: (value: $T/Node) -> *T {
    node := New(T);
    node.* = value;
    node.kind = T.KIND;
    return node;
}
```

Building a node is now one expression. `parse_call` reads the arguments and makes a `Call_Node`:

```jai program=calculator/polymorphism.jai
// name(argument, ...)
parse_call :: (p: *Parser) -> *Node {
    name := peek(p).text;
    function, found := find(FUNCTIONS, name);

    if !found return fail(p, "unknown function");

    next(p);
    next(p); // (

    args: [..] *Node;

    while true {
        arg := parse_expression(p);
        if !arg return null;

        array_add(*args, arg);
        if peek(p).kind != .COMMA break;

        next(p);
    }

    if peek(p).kind != .RIGHT_PAREN return fail(p, "expected `,` or `)`");

    next(p);

    return make(Call_Node.{ name = name, function = function, args = args });
}
```

A type that does not match makes this overload not apply, so `make(Variable.{ ... })` is an error, and another overload of `make` could take it instead.

## `$$` and `#bake_arguments`

`$$x` is a parameter that becomes a compile-time constant when the caller passes a constant, and stays an ordinary parameter otherwise. `is_constant` tells the body which case it is in, so one procedure can have a fast path for known values:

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

`#bake_arguments` goes the other way: it makes a new procedure from an existing one with some arguments fixed. Unlike a default, the baked parameters are gone from the new procedure:

```jai
#import "Basic";

limit :: (x: int, low: int, high: int) -> int {
    if x < low return low;
    if x > high return high;
    return x;
}

percent :: #bake_arguments limit(low = 0, high = 100);

main :: () {
    print("% % %\n", percent(-5), percent(42), percent(300));
}
```

The target must be a single procedure, not an overloaded name, or a polymorphic struct; baking a struct gives a struct with fewer parameters.

Every function is written twice: once as a procedure, `builtin_max`, and once as a row of `FUNCTIONS`. Forgetting the row leaves a function that is never found. And the behaviour is checked only by reading what `main` prints. The next chapter has the compiler check both, by running the calculator while it compiles.

The [polymorphism reference](../spec/polymorphism/polymorphism.md) covers the details: how arguments are matched, `$T/.[A, B]` lists of allowed types, and what a `#modify` block may change.
