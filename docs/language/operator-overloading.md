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

- The candidates for `a op b` are the overloads of `operator<text>` visible where the expression is written, plus those declared beside the struct type of each operand {#opov.2}. For an instance of a polymorphic struct, that is where the polymorphic struct is declared. They form one overload set, ranked as for a call.
- The overloads beside a type are those its own module declares and exports. One under `#scope_file` or `#scope_module` stays private, and one the module imports from elsewhere doesn't count. A struct declared inside a procedure also finds the overloads declared there.
- A named call such as `operator +(a, b)` sees only the visible overloads. Filtered re-exports and type aliases limit names, so they do not hide a type's operators from operator syntax.
- `a != b` becomes `!(a == b)` when no `operator !=` matches {#opov.6}.
- `x[i]` uses `operator []` if one matches. Otherwise it dereferences `operator *[]` {#opov.7}, which also makes it assignable {#opov.8}.
- `g[i] = v` calls `operator []=` {#opov.9}.
- A value with no type of its own, such as `g[i] = .{1, 2};` or `g[i] = .NAME;`, is built as the setter's value parameter. That parameter may name the container's own parameters, as in `value: S.T` {#opov.12}.
- Only structs, arrays, pointers, enums and distinct types can be overloaded. Numbers and bools always use builtins.
- `enum_flags` values have builtin `&`, `|` and `~` that keep the enum type {#opov.10}. They compare with a literal zero {#opov.11}.
- An untyped `.{...}` as one operand is typed by the chosen overload, like a literal call argument. Examples are `.{6.0, 6.0} * f`, `v += .{1, 2}` and `v == .{1, 2}`.
- Two equally good overloads are an ambiguity error. With no overload of that name, the literal still needs `Type.{...}`.

## Operators in generic code

Because a type's operators come with it, generic code works for any type that declares them. `u + v` on `Math.Vector2` behind `Math :: #import "Math"` calls Math's `operator +`. `interpolate :: (a: $T, b: T, t: float32) -> T { return a + (b - a) * t; }` in one module works for a vector type from another module, or from the program, without importing it. Macros and `#insert,scope()` code behave the same way.

Other Jai compilers find only the operators visible where the expression is written, so such code does not build there. The `operator_from_type_module` lint (off by default, `compatibility`) flags each use. Import the module without a name or `using` it, or call `Math.operator +(u, v)`.

When no overload matches, the error points at a namespaced alias that has one, else at a stdlib module that declares it.

## Changing it

For a new operator token, make the parser accept `operator <tok>`, then add dispatch beside the `try_*_operator_overload` functions in `sema/calls/operators.rs`. `operator_candidates` does the lookup. Tests: `tests/compiler/regressions/operator-ne-from-eq.jai`, `index-operator-fallback.jai`, `operator-overloads-of-the-operand-type.jai`, `crates/jaic/tests/operator_home_module.rs`.
