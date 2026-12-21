# Inlining

`inline` procedures and calls.

## Declaring inline procedures

A procedure is declared inline by writing `inline` after `::` in its declaration, so the keyword sits between the procedure name and its parameter list. The example below shows an inline procedure with one `float` parameter and a `float` return type.[1][2]

```jai
wrap_degrees :: inline (theta: float) -> float {
```

## Inlining call sites

The `inline` keyword can be written before a procedure call, which marks that call for inlining. It can also be applied to a call inside a larger expression, where the call is parenthesized and a field is read from its result. The example below shows an inline call inside such an expression, with the `mat4x3` field read from the result.[3][4]

```jai
object_to_world_matrix := (inline get_worldspace_transform(spawner.position + world_offset, e.scale, e.orientation)).mat4x3;
```

## Suppressing inlining

In a declaration, `no_inline` appears after `::` and before the parameter list, and the procedure it declares is not inlined. The example below shows a `no_inline` procedure that returns `true` when its first `float64` argument is less than its second.[5]

```jai
row_if_lt  :: no_inline (t: float64, x: float64) -> bool { if t <  x return true; return false; }
```

### Suppressing a single call

The `no_inline` keyword written before a single call keeps that call from being inlined, while the procedure remains declared `inline` and its other calls are still inlined. The example below calls one inline procedure with and without `no_inline`, and shows that only the marked call is not inlined.[6]

```jai
test_local_inline :: inline (x:int) { /*...*/ }
test_local_inline(2); // (3) code of test_local_inline is inlined
no_inline test_local_inline(2); // (4) not inlined
```

## Behaviour of inline procedures

Calling an inline procedure does not make a call; control passes directly into the body of the procedure at the point of use. When an inline procedure is taken as a pointer, the compiler may use a non-inlined version of it instead. A procedure value bound to a constant can be called inline, because the constant lets the compiler determine which procedure is meant.[7][8][9]

## Restrictions

An inline procedure cannot refer to variables declared in the scope of the enclosing procedure. Inlining does not work for recursive inline procedures.[10][11]

[1]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 0:26:15
[2]: @jblow-stream-rescuing-sidney-coleman-from-purgatory-3 1:51:55
[3]: @reddit-2026-07-17-can-i-inline-function-callsite-instead-oy3k3as
[4]: @jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza 2:40:31
[5]: @frading/jai-2-029-nan-handling repro_full.jai:9
[6]: @ivo-balbaert/the_way_to_jai examples/17/17.7_inlining.jai:9
[7]: @tsoding-daily-2021-12-30-importance-handling-child-process-exit-status 0:13:44
[8]: @tsoding-daily-2021-12-27-when-optimization-breaks-your-code 0:53:54
[9]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 4:30:16
[10]: @jblow-stream-2021-11-14-pre-dinner-compiler-fixing 1:26:53
[11]: @tsoding-daily-2021-12-27-when-optimization-breaks-your-code 1:03:37
