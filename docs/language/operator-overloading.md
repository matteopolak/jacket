# Operator overloading

Declare `operator +`, `==`, `[]`, `*[]`, `[]=` and the rest as procedures on your own types. Binary, unary and index operators dispatch through ordinary overload resolution {#opov.1}.

```jai
Vec :: struct { x, y: float; }
operator +  :: (a: Vec, b: Vec) -> Vec { return .{a.x+b.x, a.y+b.y}; }
operator == :: (a: Vec, b: Vec) -> bool { return a.x==b.x && a.y==b.y; }
operator [] :: (v: Vec, i: int) -> float { if i == 0 return v.x; return v.y; }
```

With these, `a + b` {#opov.3}, `a == b` {#opov.4} and `v[0]` {#opov.5} call the overloads.

## How operators resolve

- The compiler looks up `operator<text>` and filters by operand type. Operators obey ordinary lexical visibility and filtered re-exports. A type alias alone doesn't import its defining scope's overloads {#opov.2}.
- `a != b` becomes `!(a == b)` when no `operator !=` matches {#opov.6}.
- `x[i]` uses `operator []` if one matches. Otherwise it dereferences `operator *[]` {#opov.7}, which also makes it assignable {#opov.8}.
- `g[i] = v` calls `operator []=` {#opov.9}.
- A value with no type of its own, such as `g[i] = .{1, 2};` or `g[i] = .NAME;`, is built as the setter's value parameter. That parameter may name the container's own parameters, as in `value: S.T` {#opov.12}.
- Only structs, arrays, pointers, enums and distinct types can be overloaded. Numbers and bools always use builtins.
- `enum_flags` values have builtin `&`, `|` and `~` that keep the enum type {#opov.10}. They compare with a literal zero {#opov.11}.
- An untyped `.{...}` as one operand is typed by the chosen overload, like a literal call argument. Examples are `.{6.0, 6.0} * f`, `v += .{1, 2}` and `v == .{1, 2}`.
- Two equally good overloads are an ambiguity error. With no overload of that name, the literal still needs `Type.{...}`.

## Operators through a namespaced import

Only the overloads in scope are used. `u + v` on `Math.Vector2` behind `Math :: #import "Math"` is `operator-out-of-scope` ([unsupported constructs](rejected-constructs.md)). The error suggests `Math.operator +(u, v)` or `using Math;`.

When no overload exists at all, the error points at an alias that has one, else at a stdlib module that declares it.

## Changing it

For a new operator token, make the parser accept `operator <tok>`, then add dispatch beside the `try_*_operator_overload` functions in `sema/calls/operators.rs`. `operator_candidates` does the lookup. Tests: `tests/compiler/regressions/operator-ne-from-eq.jai`, `index-operator-fallback.jai`, `crates/jaic/tests/operator_home_module.rs`.
