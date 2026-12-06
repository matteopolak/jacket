# Float locals take the type their first use asks for

A local declared from an untyped float constant, such as `x := 0.1;` or `x := 4.25 + 5.5;`, has the type its literal gives it: `float32` for a short literal, `float64` for one written with many digits. When the first use of the local needs a float type, the local has that type instead.

```jai
takes_f64 :: (v: float64) -> float64 { return v; }

main :: () {
    x := 0.1;       // float32 by its literal
    takes_f64(x);   // asks for float64
    // x is a float64 holding 0.1 exactly, not a float32 widened to 0.100000001...
}
```

## What asks for a type

- An argument of a procedure that has one declaration and no `$` parameters, and is not a macro.
- A conversion to a typed float: an initializer, an assignment to a variable or member, a `return`.
- An assignment to the local of a value that has a float type, and an operation (arithmetic or comparison) between the local and such a value.
- Taking the address, `*x`. It asks for the type the local has, so a later use does not change it.

These do not ask: a call of an overloaded name (the arguments pick the overload), a `$T` parameter, `Any` (`print`), and an operation with an untyped literal (`x * 2.0`).

## Rules

- The first use that asks decides. A later use that needs another type converts as for any other variable: a wider one widens, a narrower one is an error.
- With no use that asks, the local keeps the type its literal gives it.
- A constant with more digits than a `float32` holds never becomes a `float32`; rounding it needs a cast.
- A local declared inside a macro body keeps the type its literal gives it, since the body is expanded in many places.

## How it is done

The body is checked with each such local at its default type while the uses are collected. If the first use of a local asked for another type, the body is checked again with that type. A body with no such local is checked once.
