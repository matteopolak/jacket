# Scope values and #scope_* directives

The `Scope` type, `#scope_caller`, `#scope_bind`, `#scope_make`, `#insert,scope` and member lookup on a scope value.

## Scope values

Code scopes are first-class values whose type is `Scope`, a built-in type keyword that sits alongside `Code` and `Type`. Accessing a member of a `Scope` value, such as `c1.value`, resolves the identifier starting in that scope and then searches its enclosing scopes outward. [@x-2026-12-04-2128815100828217607] [@corpus-commits-2026-12-04-update-jai-syntax-highlighting-version-version-focus-editor] [@corpus-commits-2026-12-04-2026-day-3-lungsin-advent] [@corpus-commits-2026-12-04-use-new-macro-stuff-irvingwash-metal]

## Scope directives

`#scope_ident(x)` yields a `Scope` for the scope in which the identifier `x` is declared, and that value can be given to `defer,scope(...)` to defer a statement into that scope. `#scope_make(parent)` creates a new `Scope` value whose parent is `parent`. `#scope_parent(body)` yields the scope in which a `Code` value was written. `#scope_bind(scope)(a, b)` makes the named local variables visible in `scope`. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails] [@corpus-commits-2026-12-04-use-jai-version-iterator-scopes-order-rezich-enumerated]

## Caller scope

A parameter of a `#expand` macro whose default value is `#scope_caller` is bound, at each call, to the scope of the calling code. Ordinary parameters may come before it, as in `(path: string, caller := #scope_caller)`, and the macro may declare a return type, as in `-> bool #expand`. When such a macro is declared inside a procedure body, it reaches the caller's local variables through that scope parameter. [@corpus-commits-2026-12-04-basic-clipping-through-glscissor-gabrielmfern-forbear] [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel] [@corpus-commits-2026-12-04-update-jai-parser-jai-version-hgranthorner-jails] [@corpus-commits-2026-12-04-2026-day-3-lungsin-advent]

## Passing scopes

A `Scope` value can be given as an argument to another macro whose parameter has type `Scope`, as in `Beta(c1)` when `Beta` is declared as `Beta :: (c1: Scope, c2 := #scope_caller) #expand`. The receiving macro then looks up identifiers in two scopes: the scope it was handed and its own `#scope_caller` scope. A `Scope` value received through `#scope_caller` may also be passed on again. [@x-2026-12-04-2128815100828217607] [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

## Inserting code

`#insert,scope(S) body;` inserts the `Code` value `body` so that its identifiers resolve in the scope `S`. The `(remove=...)` argument list follows the scope argument. In a `for_expansion`, the loop body is run with `#insert,scope(body_scope) body;`, which follows `#scope_bind(iterators)(it, it_index);`, where `body_scope` is the scope of the loop body. A `Code` parameter can also serve as the target scope: `#insert,scope(filter_code) #code ...` inserts the following code block into the scope from which the `filter_code` argument came. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails] [@corpus-commits-2026-12-04-use-jai-version-iterator-scopes-order-rezich-enumerated] [@corpus-commits-2026-12-02-validate-quick-lambda-stuart-mouse]
