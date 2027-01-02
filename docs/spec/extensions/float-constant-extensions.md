# Float constant extensions

The type `jaic` gives an untyped float constant that nothing else types.

Extends [Type inference](../types/type-inference.md).

## Inferred variables

An untyped float constant that nothing gives a type becomes a `float32` when a `float32` holds it as written, and a `float64` otherwise. That covers variables, parameters and members whose type is inferred from one, `Any` arguments such as `print(1.5)` and `$T` arguments. A constant declared with `::` stays untyped, keeping `float64` precision until something gives it a type.

```jai
#import "Basic";

PLAIN :: 0.1;               // untyped, float64 precision
TYPED: float32 : 0.5;       // float32

Style :: struct {
    opacity := 1.0;         // float32
}

fade :: (alpha: float32, opacity := 1.0) {   // opacity is a float32
}

main :: () {
    local := 2.5;           // float32
    folded := 2 * 1.5;      // float32
    wide := 1.0e39;         // float64: a float32 can't hold it
    print("% % % %\n", size_of(type_of(local)), size_of(type_of(folded)), size_of(type_of(wide)), 1.5);
    print("%\n", cast(float64) PLAIN == 0.1);
}
```

```text
4 4 8 1.5
true
```

A declared type wins, so `v: float64 = 0.5;` is a `float64`. A literal a `float32` can't hold as written, one with a large exponent or more than eight digits after the point (`x := 0.123456789;`), stays `float64`, and only a cast rounds it. How a variable is used afterwards doesn't change its type: `x := 1.0;` is a `float32` whether it goes to a `float64` parameter, to `floor` or nowhere, and with both `Math` and `POSIX` imported, `floor(12 * x)` calls `Math`'s `float32` one.

## Constants in context

A context that asks for `float32`, such as `v: float32 = 0.5;`, an argument of a `float32` parameter or `x * 0.5` with a `float32` `x`, gives the constant that type. Where a procedure has `float32` and `float64` overloads, a literal a `float32` holds picks the `float32` one, as in `sqrt(9.0)`, and so does an integer variable meeting such a constant (`lerp(a, n * 0.5, t)`).

A `float16` takes a constant the same way: `h: float16 = 0.1;` and `h * 0.1` are both `float16`, rounded to the three or so digits it keeps. A number that would become infinity or zero, such as `100000.0`, is an error, and so is a `0h` pattern of 8 or 16 digits. `cast(float16) 100000.0` rounds it to infinity.

An integer meeting an untyped float constant becomes the float type the context expects, and otherwise `float32`: `v: float32 = n * 0.5`, `v := n * 0.5`, `v := ticks() / 1000.0` and `get_rect(x * 0.5, ...)` are all `float32`, and so is a typed integer constant in `WIDTH / 2.0 - 100`, while a comparison keeps the constant's own precision. The arms of an `ifx` that are untyped float constants are `float32` where nothing else types them, so `v * (ifx c then 0.9 else 1.0)` multiplies by a `float32`.

A `$T` takes the type of a typed argument over an untyped constant, so `max(0.0, x)` and `max(x, 0.0)` with a `float32` `x` are `float32`, and with only untyped constants, `max(0.0, 1.0)` is too.

## float128

An untyped float constant gives the value its expression has in the format that uses it. Where that is `float128`, every literal is read from its digits and every operation is done in `float128`, also through names, arguments and defaults: with `C :: 0.1 * 3;`, `q: float128 = C;` holds `float128`'s three tenths. A constant that has a type keeps that type's value, so after `D: float64 : 0.1;`, `q: float128 = D;` holds `float64`'s nearest value to 0.1. Used as `float64` or `float32`, a constant is computed in `float64`. A `float16` literal is rounded from its digits; `float16` arithmetic on constants is done in `float64` and then rounded, as for `float32`. Code that a metaprogram rebuilds from its nodes has only `float64`'s digits, since a literal node holds `_float64`.
