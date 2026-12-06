# Untyped float constants are float64

An untyped float constant that nothing gives a type is a `float64`, however few digits it has. That holds for `Any` arguments such as `print(1.5)`, `$T` arguments, constants declared with `::`, and locals.

```jai
PLAIN :: 0.5;               // float64
TYPED: float32 : 0.5;       // float32

main :: () {
    local := 2.5;           // float64
    print("%\n", 1.5);      // a float64 is passed
}
```

A context that asks for `float32` gives the constant that type: `v: float32 = 0.5;`, an argument of a `float32` parameter, `x * 0.5` with a `float32` `x`.

## Locals take the type their uses ask for

A local declared from an untyped float constant, such as `x := 0.1;` or `x := 4.25 + 5.5;`, is a `float32` when every use of it that asks for a type asks for `float32` and the constant fits one. A local with no use that asks, or with uses that ask for different types, is a `float64`.

```jai
takes_f32 :: (v: float32) -> float32 { return v; }

main :: () {
    a := 0.1;
    takes_f32(a);   // a is a float32

    b := 0.1;
    b = 2.0 * takes_f32(1);   // b is a float32

    c := 0.1;       // c is a float64: nothing asks
}
```

A `float32` use of a `float64` local is an error, as for any `float64` variable. Cast it, or declare the local with its type: `x: float32 = 0.1;`.

## What asks for a type

- An argument of a procedure that has one declaration and is not a macro, for a parameter whose type does not use `$` (`dt: float32`).
- A conversion to a typed float: an initializer, an assignment to a variable or member, a `return`.
- An assignment to the local of a value that has a float type, and an operation (arithmetic or comparison) between the local and such a value.
- The address `*x` given to a pointer parameter or variable: it asks for the type pointed to.

These do not ask: a call of an overloaded name (the arguments pick the overload), a `$T` parameter, `Any` (`print`), and an operation with an untyped constant (`x * 2.0`), or with a value computed from the local itself.

## Rules

- A constant that a `float32` does not hold as written never gives a `float32` local. More than eight digits after the point, or a large exponent, needs a cast.
- A local declared inside a macro body is a `float64`, since the body is expanded in many places.
- Where a procedure has both `float32` and `float64` overloads, a literal that a `float32` holds as written picks the `float32` one: `sqrt(9.0)` is the `float32` overload.
- An integer variable meeting an untyped float constant becomes the float type the context expects, otherwise `float64`: `n * 0.5` is a `float64`, and `v: float32 = n * 0.5` is a `float32`.
- A `$T` takes the type of a typed argument over an untyped constant: `max(0.0, x)` with a `float32` `x` is a `float32`, as is `max(x, 0.0)`. With only untyped constants, `max(0.0, 1.0)` is a `float64`.

## How it is done

The body is checked with each such local as a `float32` while the uses are collected. A local whose uses did not all ask for `float32` is a `float64` and the body is checked again. A body with no such local is checked once.
