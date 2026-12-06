# Untyped float constants and float variables

An untyped float constant that nothing gives a type is a `float64`, however few digits it has. That holds for `Any` arguments such as `print(1.5)`, `$T` arguments, and constants declared with `::`.

A variable, parameter or member whose type is inferred from an untyped float constant is a `float32`. A constant declared with `::` stays untyped and keeps `float64` precision.

```jai
PLAIN :: 0.1;               // untyped, float64 precision
TYPED: float32 : 0.5;       // float32

Style :: struct {
    opacity := 1.0;         // float32
}

fade :: (alpha: float32, opacity := 1.0) {   // opacity is a float32
}

scale := 1.0;               // a global float32

main :: () {
    local := 2.5;           // float32
    folded := 2 * 1.5;      // float32
    print("%\n", 1.5);      // a float64 is passed
    assert(cast(float64) PLAIN == 0.1);
}
```

A declared type wins: `v: float64 = 0.5;` is a `float64`. A float `float32` cannot hold stays `float64`: a large exponent (`1.0e39`) or more than eight digits after the point (`x := 0.123456789;`). Only a cast rounds those to `float32`.

The uses of a variable do not change its type. `x := 1.0;` is a `float32` whether it is passed to a `float64` parameter, given to `floor`, or never used. With `Math` and `POSIX` both imported, `floor(12 * x)` calls the `float32` `floor` of `Math`.

## Rules

- A context that asks for `float32` gives an untyped constant that type: `v: float32 = 0.5;`, an argument of a `float32` parameter, `x * 0.5` with a `float32` `x`.
- Where a procedure has both `float32` and `float64` overloads, a literal that a `float32` holds as written picks the `float32` one: `sqrt(9.0)` is the `float32` overload.
- An integer variable meeting an untyped float constant becomes the float type the context expects, otherwise `float64`: `type_of(n * 0.5)` is `float64`, `v: float32 = n * 0.5` is a `float32`, and so is `v := n * 0.5`, as it is a variable declared from untyped constants. The same holds for a choice between them: `v := ifx c then 0.9 else WIDTH` is a `float32`.
- A `$T` takes the type of a typed argument over an untyped constant: `max(0.0, x)` with a `float32` `x` is a `float32`, as is `max(x, 0.0)`. With only untyped constants, `max(0.0, 1.0)` is a `float64`.
