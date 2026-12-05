# Scope values and #scope_* directives

The `Scope` type, `#scope_caller`, `#scope_bind`, `#scope_make`, `#insert,scope` and member lookup on a scope value.

## The `Scope` type

The name `Scope` denotes a built-in type, listed alongside `Code` and `Type`. [@corpus-commits-2026-12-04-update-jai-syntax-highlighting-version-version-focus-editor]

A scope is a first-class value, and values of that kind have the type `Scope`. [@x-posts-2026-12-04-valigo-post-new-jai-code-scopes-2128815100828217607]

## Capturing the caller's scope

An `#expand` macro whose parameter defaults to `#scope_caller` binds that parameter to the scope at the call site, as in `Alpha :: (c1 := #scope_caller) #expand { ... }`. [@x-posts-2026-12-04-valigo-post-new-jai-code-scopes-2128815100828217607]

The defaulted scope parameter may come after other parameters, for instance `caller := #scope_caller` placed after `path: string`. [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]

The `#expand` directive may be combined with a return type, as in `-> bool #expand`. [@corpus-commits-2026-12-04-update-jai-parser-jai-version-hgranthorner-jails]

A macro declared inside a procedure body can access that procedure's local variables through a scope parameter. [@corpus-commits-2026-12-04-2026-day-3-lungsin-advent]

## Member access

Reading a member through a `Scope` value resolves that identifier by ordinary identifier resolution, beginning in the scope the value refers to and continuing outward through its enclosing scopes. [@x-posts-2026-12-04-valigo-post-new-jai-code-scopes-2128815100828217607]

A member access such as `scope.r` or `scope.grid[i][j]` yields the variable of that name declared in the passed scope. [@corpus-commits-2026-12-04-2026-day-3-lungsin-advent]

## Passing scope values

A macro may pass a `Scope` value, including one it received from `#scope_caller`, to another macro that declares a parameter of type `Scope`. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails] [@x-posts-2026-12-04-valigo-post-new-jai-code-scopes-2128815100828217607]

Within one macro, member lookups may target two scopes at once: the `Scope` argument it was handed and its own `#scope_caller` scope. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

## Creating and naming scopes

The directive `#scope_ident` takes an identifier `x` and returns a `Scope` for the scope where `x` is declared. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

A `Scope` obtained this way may serve as the target of `defer,scope(...)`, so that a statement is deferred there. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

Calling `#scope_make` with an argument `parent` produces a fresh `Scope` that has `parent` as its enclosing scope. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

The `#scope_parent` directive, applied to a `Code` value, returns the scope that the given code originated in. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

## Binding locals to a scope

`#scope_bind` takes a target scope in its first argument list and local names in its second, and binds those locals into the target. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

In a loop macro, the target may be a scope produced by `#scope_make`. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

Within a `for_expansion`, `#scope_bind(iterators)(it, it_index);` exposes `it` and `it_index` to the loop body through the `iterators` scope, in place of declaring them with a backtick prefix. [@corpus-commits-2026-12-04-use-jai-version-iterator-scopes-order-rezich-enumerated]

## Insertion

Applying `#insert,scope` with a `Scope` argument `S` to a `Code` value makes that code's identifiers resolve inside `S`. [@corpus-commits-2026-12-04-use-jai-version-iterator-scopes-order-rezich-enumerated]

Any further argument list, such as `(remove=...)`, follows the scope argument. [@corpus-commits-2026-12-04-use-jai-version-iterator-scopes-order-rezich-enumerated]

A `for_expansion` runs the loop body with `#insert,scope(body_scope) body;` after the `#scope_bind(iterators)(it, it_index);` call. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

The target scope of an insertion may be a `Code` parameter, as in `#insert,scope(filter_code) #code ...`, which places the block that follows into the scope in which that argument originated. [@corpus-commits-2026-12-02-validate-quick-lambda-stuart-mouse]
