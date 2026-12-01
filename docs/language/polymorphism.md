# Polymorphism and baking

Polymorphic procedures and structs use `$T`, `$N` and `$T/Constraint`. The compiler instantiates each once per distinct set of constant arguments {#poly.1}. `#bake_arguments` makes a new procedure or struct with some parameters fixed.

```jai
mx       :: (a: $T, b: T) -> T { if a > b return a; return b; }
mk       :: ($T: Type, v: $U) -> T { return cast(T) v; }
poly_ret :: (a: $A, f: (A) -> $R) -> R { return f(a); }

mx(3, 4)  mx(1.5, 0.5)     // 4 1.5
mk(float, 3)               // 3
poly_ret(4, x => x + 0.5)  // 4.5

widen    :: (x: $T) -> $R #modify { R = float64; } { return cast(R) x; }
positive :: ($n: int) -> int #modify { return n > 0, "n must be positive"; } { return n; }

add3    :: (a: int, b: int, c: int) -> int { return a*100 + b*10 + c; }
with_b  :: #bake_arguments add3(b = 5);          // with_b(1, 2) == 152
IntPair :: #bake_arguments Pair(T = int);        // Pair :: struct ($T: Type, $N: int)
```

The results in the comments come from these cases:

- `$T` inferred from an argument {#poly.2}.
- An explicit `$T: Type` {#poly.3}.
- `[] $T` from an array {#poly.4}.
- `$R` from a lambda's result {#poly.5}.
- A constant `$N` {#poly.6}.

## Inference and restrictions

- A constant parameter with a declared bool, number or enum type, such as `$N: s32`, takes its argument as a runtime parameter does. So `f(true)` or `f("x")` is an error.
- A constant parameter's type may name an earlier parameter's binding. `($c: $C, $e: C.E)` reads `C.E` once `C` is bound.
- Struct parameters can bind variables inside their type, as in `struct (x: [$N] $T)`. The bound variables join the instance key {#poly.12}. They may be variadic: `struct(types: ..Type)`.
- `$T/Entity` matches `Entity` or a struct with it as an `#as` base {#poly.13}. A failed match lets other overloads win {#poly.14}. On an array or slice element, `$T` takes any element type {#poly.21}.
- A `$T/.[A, B]` restriction, or `Name :: Type.[A, B]`, admits only the listed types.
- A parameter typed with a bare polymorphic struct, such as `r: *Reflector`, makes the procedure polymorphic and accepts any instance {#poly.15}. A struct holding an instance as an `#as` member also matches and keeps its own type inside the body {#poly.16}.
- `$$x` is baked when the argument (or default) is constant. It stays a runtime parameter otherwise, so `#if x` works in the body: `skip :: (p: *$T, $$must := false) { #if must ... }` {#poly.17}.
- An `ifx` argument binds `$T` from its first branch with a type of its own.

### Parameter defaults

A parameter's default is checked against the instance's parameter type once per instantiation, even when the call passes that parameter.

- With `f :: (x: $T, y: T = 5)`, `f("a", "b")` is an error at the `5`, with a note at the call: ``f` is instantiated here with `T = string` ``.
- A default that fits the instance changes nothing.
- Defaults that are `#caller_location` or `#caller_code`, and parameters without a declared type, are not checked this way.

### Errors in an instance's body

An error in the body of an instance carries a note at the call that made it, naming what the variables were bound to: ``f` is instantiated here with `T = s64` ``.

## #modify

A `#modify` block runs at compile time once per polymorph, before the instance exists.

- Type variables are assignable `Type` values. Unbound ones start as `void`.
- Baked `$x` values and inferred value variables (`$N`, `$C`) are constants. jaic also lets the block read inferred value variables such as `N`.
- Whatever the block leaves in a type variable becomes the binding, even a `$R` that appears only in the return type.
- `return false, "why"` rejects the call {#poly.18}.
- Inside the block a type variable is a runtime value, so use `(cast(*Type_Info) V).runtime_size` instead of `size_of(V)`.
- A `#modify` on something with no polymorph variables is an error at the `#modify`, called or not, since it would never run {#poly.19}.
- A procedure whose only polymorph-like parameters are `$$x` is accepted. The block runs for calls that bake `x`, not for runtime calls {#poly.20}.

## #bake_arguments

- Named parameters are bound, and the result takes the rest in order {#poly.7}. Baking a struct leaves a struct taking the remaining parameters {#poly.8}.
- The target must be a single procedure or polymorphic struct {#poly.9}. Extra arguments give "too many arguments to #bake_arguments" {#poly.10}.
- Baked struct instances are instances of the origin, so a `$V/Vec3` restriction accepts only matching ones {#poly.11}.

## Changing it

Instances are created by `instantiate` in `sema/procs.rs` (structs: `instantiate_struct` in `sema/structs.rs`). New inference rules go in `sema/calls/infer.rs`. Baking is `check_bake` in `sema/bake.rs`. Type info lists baked parameters first in a struct's members, so keep that order. Tests: `tests/compiler/regressions/modify-polymorph-forms.jai`, `baked-struct-restriction.jai`, `lang-poly-misc.jai`.
