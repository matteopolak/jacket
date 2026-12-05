# Macros and custom iteration

Mark a procedure `#expand` to inline it at the call site {#macro.1}. A macro can:

- leave its caller with `return,invoker` and defer cleanup to the caller's scope with `defer,scope(caller)` {#macro.2};
- take `Code` arguments and `#insert` them {#macro.3};
- take the caller's scope as a `Scope` value and read names through it;
- implement `for` over user types through `for_expansion` {#macro.4}.

```jai
macro_ret :: (v: int) #expand { if v > 2 { return,invoker v * 10; } }
reads_caller :: (caller := #scope_caller) #expand { caller.counter += 1; }
with_code :: (c: Code) #expand { #insert c; }
with_code(print("inserted\n"));
```

## Macros

- A plain `return` leaves the macro. Its values fill the macro's declared results, so a macro without results returns none, as a procedure does.
- `return,invoker` leaves the procedure that invoked the macro, with that procedure's results.
- `defer,scope(s) statement` runs the statement when the scope `s` ends instead of the current block. With `s` from `#scope_caller` it runs at the end of the caller's block. It runs once, if the `defer` was reached, in reverse order with that scope's other cleanup {#macro.5}.
- `push_context,defer_pop(s) ctx;` pushes `ctx` until the scope `s` ends.
- The scope must be open where the statement runs: a block of the same procedure around it, or a block around the macro's call (`scope-not-open`).
- The older backtick forms still work and mean the same: `` `return `` is `return,invoker`, a backtick `defer` or `push_context,defer_pop` belongs to the caller's block. They are deprecated: the program's own files warn (`deprecated-backtick`), and `jacket migrate` rewrites them. A backtick that declares a name has no replacement and does not warn.
- A backtick declaration, such as `` `thing := New(int); ``, is visible to the caller afterward {#macro.6}.
- Backticks apply per name. `` status, `it := next(); `` declares `it` in the caller and `status` in the macro {#macro.13}.
- `` #if #exists(`name) `` asks the caller's scope. A macro called twice can declare a caller variable once and assign it after {#macro.14}.
- A `Code` variable passed to a `Code` parameter passes its value, not its name {#macro.7}.
- `code_of(proc)` returns a procedure's `Code`, header included {#macro.15}.
- `#code return` with no value is the code of a bare `return`. It ends at the `)` or `,` that closes its argument: `check(cond, #code return)` {#macro.16}.
- In an array literal whose element type is `Code`, a bare name is the code of that name, not its value. This applies to `[2] Code = .[a, b]`, to an argument for `[] Code`, and to a struct argument for `$systems: [$N] Code`. `N` is the literal's length {#macro.17}.

## Scopes

A scope of the program is a value of type `Scope`. A macro parameter whose default is `#scope_caller` receives the scope the macro is called from. A `Scope` can be passed on to another macro, and `scope.name` resolves `name` as an identifier written in that scope would: in the scope itself, then outward through the scopes enclosing it.

```jai
Add_Values :: (c1 := #scope_caller) #expand {
    value := 19;
    Sum(c1);
}

Sum :: (c1: Scope, c2 := #scope_caller) #expand {
    print("Result is %\n", c1.value + c2.value);   // 23 + 19
}

main :: () {
    value := 23;
    Add_Values();   // prints Result is 42
}
```

- `scope.name` is a variable, constant or procedure like any other name: it can be assigned (`caller.total += 1`) and called (`caller.twice(3)`).
- A name that neither the scope nor any scope around it declares is an error (`scope-member-unknown`), which lists the scopes searched.
- `#scope_caller` has a value only as the default of a macro parameter (`scope-caller`). A procedure that is not `#expand` cannot take a `Scope` parameter (`scope-parameter-not-macro`).
- A `Scope` is a compile-time value. A constant can hold one (`here :: #scope_current;`), but it cannot be stored in a variable, struct or array, returned, printed or passed to a procedure that is not a macro (`scope-at-runtime`).
- A procedure declared inside the macro cannot reach the caller's locals through a `Scope`, as it cannot reach them by name.

Other directives name scopes:

| Directive | Scope |
|-----------|-------|
| `#scope_current` | the scope it is written in |
| `#scope_ident(x)` | the scope that declares `x`, searching outward |
| `#scope_parent(s)` | the scope around the `Scope` `s`, or the scope a `Code` value was written in |
| `#scope_make(s)` | a new empty scope inside `s` |

`#scope_bind(s)(a, b);` makes the declarations `a` and `b`, as they resolve where the statement is, visible in the scope `s`. `#insert,scope(s) code` checks the code as if written in `s`: its names resolve there first. Together they put names between inserted code and the scope it came from:

```jai
each_row :: (rows: int, body: Code) #expand {
    names :: #scope_make(#scope_parent(body));
    for row: 0..rows-1 {
        square := row * row;
        #scope_bind(names)(row, square);
        #insert,scope(names) body;
    }
}

each_row(3, #code { print("% %\n", row, square); });
```

- An operand that is not a `Scope` is an error (`scope-expected`). So is a name `#scope_bind` cannot find here.
- Cleanup deferred to a scope made with `#scope_make` runs when the insertion into it ends.

Sources: [@x-2026-12-04-2128815100828217607], [@hgranthorner/jails, tests/fixtures/scopes/main.jai:49], [@kevinw/peel-c94c182cff8, modules/imgui_extra.jai:30]

## for_expansion

`for x: value` on a struct looks up a `for_expansion` macro for the operand type. The macro gets:

- the value, or its address if the parameter is a pointer;
- the body as `Code`;
- a constant `For_Flags`;
- optionally, two `Scope` parameters, `iterators` and `body_scope`.

With the `Scope` parameters, it binds its `it` and `it_index` into `iterators` with `#scope_bind` and inserts the body with `#insert,scope(body_scope)`. The body sees the names under the ones the loop gives them (`for v, i: x`).

```jai
Bag :: struct { items: [3] int = .[1, 2, 3]; }
for_expansion :: (bag: *Bag, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope) #expand {
    for i: 0..bag.items.count-1 {
        it := bag.items[i];
        it_index := i;
        #scope_bind(iterators)(it, it_index);
        #insert,scope(body_scope) body;
    }
}
for b { s += it * 10 + it_index; }
```

Without them, it declares `it` and `it_index` in the caller with backticks and inserts the body with `#insert body` {#macro.8}. This older form still works.

Sources: [@rezich/enumerated_array-a45ae6114f8, module.jai:301], [@kevinw/peel-c94c182cff8, modules/Objective_C_Tools.jai:84]

- `for :walk x, i: b` selects a named expansion `walk` {#macro.9}.
- Naming the index hides the macro's `it_index` from the body {#macro.10}.
- A loop inside an expansion can declare its names in the caller by writing them with a backtick. ``for c, `it_index: text`` gives the body `it_index` but not `c`. Each name counts on its own. It works whether `text` is an array or has a `for_expansion` of its own.
- An expansion can forward its body to another one {#macro.11}. Overloads on different types coexist {#macro.12}.
- `break` and `continue` in the inserted body leave through the expansion's innermost loop and run the defers registered inside it. So `defer i += 1;` before `#insert body;` advances on `continue`.

## Changing it

- Inlining is `expand_macro` in `sema/calls/macro_expand.rs`. `macro_code_args` picks which arguments pass as `Code`.
- `bind_scope_macro_param` in the same file binds `Scope` parameters as constants (`Value::Scope`). `scope_member` in `sema/expr/idents.rs` resolves `scope.name`; `ensure_storage_type` and `ensure_complete` reject a `Scope` that would need storage.
- The `#scope_*` directives and `#scope_bind` are in `sema/expr/scopes.rs`.
- Each cleanup region records the scope it is the lifetime of (`FnCtx::mark_defers`). `scope_cleanup_owner` in `sema/stmt/block.rs` finds the region of `defer,scope(s)` and `push_context,defer_pop(s)`; `register_defer` puts the entry at the end of it, behind a flag the statement sets.
- Loop-body plumbing is `ForBody` in `sema/lower.rs`. The lookup is `check_for_expansion` in `sema/stmt/loops.rs`, which passes the loop's scope as `iterators` and `body_scope` when an expansion takes them, and `insert_for_body` in `sema/stmt/insert.rs` declares the body's names.
- `Code` and `For_Flags` come from the preload.
- Tests: `tests/compiler/regressions/for-expansion-*.jai` and `for-backtick-single-name.jai`; the `scope-*`, `defer-scope` and `return-invoker` rows of `tests/compiler/language/manifest.json`; `tests/compiler/semantics/program-print-scopes.jai`.
