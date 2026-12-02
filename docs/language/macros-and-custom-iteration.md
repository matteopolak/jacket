# Macros and custom iteration

Mark a procedure `#expand` to inline it at the call site {#macro.1}. A macro can:

- reach into the caller with backtick names, `` `return `` and `` `defer `` {#macro.2};
- take `Code` arguments and `#insert` them {#macro.3};
- implement `for` over user types through `for_expansion` {#macro.4}.

```jai
macro_ret :: (v: int) #expand { if v > 2 { `return v * 10; } }
reads_caller :: () #expand { `counter += 1; }
with_code :: (c: Code) #expand { #insert c; }
with_code(print("inserted\n"));
```

## Macros

- A plain `return` leaves the macro. Its values fill the macro's declared results, so a macro without results returns none, as a procedure does.
- A backtick `defer` runs at the end of the caller's block {#macro.5}.
- A backtick declaration, such as `` `thing := New(int); ``, is visible to the caller afterward {#macro.6}.
- Backticks apply per name. `` status, `it := next(); `` declares `it` in the caller and `status` in the macro {#macro.13}.
- `` #if #exists(`name) `` asks the caller's scope. A macro called twice can declare a caller variable once and assign it after {#macro.14}.
- A `Code` variable passed to a `Code` parameter passes its value, not its name {#macro.7}.
- `code_of(proc)` returns a procedure's `Code`, header included {#macro.15}.
- `#code return` with no value is the code of a bare `return`. It ends at the `)` or `,` that closes its argument: `check(cond, #code return)` {#macro.16}.
- In an array literal whose element type is `Code`, a bare name is the code of that name, not its value. This applies to `[2] Code = .[a, b]`, to an argument for `[] Code`, and to a struct argument for `$systems: [$N] Code`. `N` is the literal's length {#macro.17}.

## for_expansion

`for x: value` on a struct looks up a `for_expansion` macro for the operand type. The macro gets:

- the value, or its address if the parameter is a pointer;
- the body as `Code`;
- a constant `For_Flags`.

It declares `it` and `it_index` with backticks {#macro.8}.

```jai
Bag :: struct { items: [3] int = .[1, 2, 3]; }
for_expansion :: (bag: *Bag, body: Code, flags: For_Flags) #expand {
    for i: 0..bag.items.count-1 { `it := bag.items[i]; `it_index := i; #insert body; }
}
for b { s += it * 10 + it_index; }
```

- `for :walk x, i: b` selects a named expansion `walk` {#macro.9}.
- Naming the index hides the macro's `it_index` from the body {#macro.10}.
- A loop inside an expansion can declare its names in the caller by writing them with a backtick. ``for c, `it_index: text`` gives the body `it_index` but not `c`. Each name counts on its own. It works whether `text` is an array or has a `for_expansion` of its own.
- An expansion can forward its body to another one {#macro.11}. Overloads on different types coexist {#macro.12}.
- `break` and `continue` in the inserted body leave through the expansion's innermost loop and run the defers registered inside it. So `defer i += 1;` before `#insert body;` advances on `continue`.

## Changing it

- Inlining is `expand_macro` in `sema/calls/macro_expand.rs`. `macro_code_args` picks which arguments pass as `Code`.
- Loop-body plumbing is `ForBody` in `sema/lower.rs`. The lookup is `check_for_expansion` in `sema/stmt/loops.rs`, and `insert_for_body` in `sema/stmt/insert.rs` declares the body's names.
- `Code` and `For_Flags` come from the preload.
- Tests: `tests/compiler/regressions/for-expansion-*.jai` and `for-backtick-single-name.jai`.
