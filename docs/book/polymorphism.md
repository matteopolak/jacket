# Polymorphism

Jai's generics are ordinary procedures and structs with compile-time parameters. A `$` marks a parameter whose value the compiler fixes at each call, and the compiler writes a copy of the procedure for each set of values it sees. There is no separate trait or concept language: constraints are a base struct to match, or Jai code that runs while compiling.

## Polymorphic procedures

A `$` before a name in a parameter list declares a type variable. `$T` takes its value from the argument, and every other `T` in the header must then match:

```jai
#import "Basic";

largest :: (values: [] $T) -> T {
    best := values[0];
    for values if it > best best = it;
    return best;
}

main :: () {
    print("%\n", largest(int.[3, 9, 4]));
    print("%\n", largest(float.[2.5, -1, 0.75]));
    print("%\n", largest(u8.[7, 200, 31]));
}
```

Each call makes its own copy of `largest`, called a polymorph: one where `T` is `int`, one for `float`, one for `u8`. Each copy is checked and compiled like hand-written code, so there is no cost at run time for the generality.

A type the body does not work for fails to compile, at the line that does not fit. Strings have `==` but no `>`:

```jai compile_fail
#import "Basic";

largest :: (values: [] $T) -> T {
    best := values[0];
    for values if it > best best = it;
    return best;
}

main :: () {
    print("%\n", largest(string.["pear", "apple", "plum"]));
}
```

## Types as values

A type is a value of type `Type`. A parameter `$T: Type` takes a type itself, which is how `New(Node)` from [The context and allocators](memory.md) knows what to make:

```jai
#import "Basic";

filled :: ($T: Type, count: int, value: T) -> [] T {
    result := NewArray(count, T);
    for *result it.* = value;
    return result;
}

main :: () {
    zeros := filled(float, 3, 0);

    defer array_free(zeros);

    names := filled(string, 2, "?");

    defer array_free(names);

    print("% %\n", zeros, names);
}
```

`$` also works on values that must be known while compiling. `$N: int` makes a constant parameter, and a fixed array's size can depend on it.

## Constraints

Code inside a polymorph can test its type with `#if`, which keeps or drops code while compiling. `#modify` goes further and runs before a polymorph is made, rejecting a type with a message of your own:

```jai
#import "Basic";

sum :: (values: [] $T) -> T
#modify {
    info := cast(*Type_Info) T;
    return info.type == .INTEGER || info.type == .FLOAT, "sum needs numbers";
}

{
    total: T;
    for values total += it;
    return total;
}

main :: () {
    print("%\n", sum(int.[1, 2, 3]));
    print("%\n", sum(float.[0.5, 0.25]));
}
```

Call `sum(string.["a"])` to see the message. The `Type_Info` it reads is how a program looks at types, the subject of [Type info and generated code](type-info.md).

## Restricting to a base struct

`$T/Entity` accepts `Entity` or any struct that has an `Entity` as an `#as` member ([Structs, enums and unions](structs-and-enums.md)). Inside the procedure the members of `Entity` are available, and `T` is still the caller's own type, so the procedure can return it:

```jai
#import "Basic";

Entity :: struct {
    name: string;
    health := 100;
}

Monster :: struct {
    using #as base: Entity;
    damage := 5;
}

heal :: (target: *$T/Entity, amount: int) -> T {
    target.health += amount;
    return target.*;
}

main :: () {
    orc: Monster;
    orc.name = "orc";
    healed := heal(*orc, 5);
    print("% is a %\n", healed, type_of(healed));
}
```

A type that does not match makes this overload not apply, so another overload of `heal` can take it instead.

## Baking a value when it is known

`$$x` is a parameter that becomes a compile-time constant when the caller passes a constant, and stays an ordinary parameter otherwise. `is_constant` tells the body which case it is in, so one procedure can have a fast path for known values:

```jai
#import "Basic";

repeat :: (text: string, $$times: int) {
    #if is_constant(times) print("[% known while compiling] ", times);
    else print("[known at run time] ");

    for 1..times print("%", text);
    print("\n");
}

main :: () {
    repeat("ab", 3);

    n := 2;
    repeat("ab", n);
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

## Polymorphic structs

A struct can take parameters too. This one is a fixed-size stack for any element type:

```jai
#import "Basic";

Stack :: struct(T: Type, CAPACITY: int) {
    items: [CAPACITY] T;
    count: int;
}

push :: (stack: *Stack, value: stack.T) -> ok: bool {
    if stack.count == stack.CAPACITY return false;
    stack.items[stack.count] = value;
    stack.count += 1;
    return true;
}

pop :: (stack: *Stack) -> stack.T {
    stack.count -= 1;
    return stack.items[stack.count];
}

main :: () {
    s: Stack(string, 2);
    print("% % %\n", push(*s, "a"), push(*s, "b"), push(*s, "c"));
    print("% %\n", pop(*s), pop(*s));
}
```

`Stack(string, 2)` is a type of its own, made from the struct with those parameters. `push` takes any `*Stack` and reads the element type back as `stack.T`, so one procedure serves every kind of stack.

The [polymorphism reference](../language/polymorphism.md) covers the details: how arguments are matched, `$T/.[A, B]` lists of allowed types, and what a `#modify` block may change.
