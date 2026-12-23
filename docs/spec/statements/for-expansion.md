# for_expansion and iterator macros

`for_expansion` macros, iterator names and loop controls.

## Definition

A for expansion is a macro through which a `for` loop iterates over a value. A `for` loop uses the macro named `for_expansion` unless the loop names another. `for_expansion` is not a reserved word, so it can name another entity, such as a macro with different arguments.[1][2][3][4][5][6]

## Overload resolution

Overload resolution for the expansion works as it does for ordinary functions, and the iterated value's type counts as the first parameter. For macro overloads, the implicit cast to `Code` and its casting distance are taken into account, so a closer match is preferred.[7][8][9]

## Signature

The first parameter of a `for_expansion` macro is the iterated value, taken by value or by pointer, and auto-dereference lets a by-pointer expansion be used with a value. It is followed by `body: Code` and `flags: For_Flags`. An expansion may declare two more `Scope` parameters, conventionally named `iterators` and `body_scope`, as in `(array: *$T, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope)`.[10][7][11] When a type has expansions for both the value and the pointer, a loop over a variable or member uses the pointer one, and a loop over a value with no address, such as a call's result, uses the by-value one.[12]

## Loop syntax

A type such as a hash table is iterated by its for expansion, so `for table;` runs that macro. A loop can name its iterator with a colon after the name.[13][14][15]

```jai
for foo: VALUES { ... }
```

## Loop body insertion

The expansion places the loop body with `#insert body;`, so the body is part of the expanded loop and is not called as a procedure.[16][17]

```jai
#insert body;
```

A `for` loop over a custom type is replaced by the expansion. The expansion may choose different code at compile time from a value passed to it.[18][19]

## Named iteration variables

An expansion declares `it` and `it_index` with a backtick, or binds them with `#scope_bind`, and a loop such as `for v, k: table` renames them to `v` and `k`. These names are not known outside the expansion unless they are exported in one of those two ways.[20][21][22]

The backtick form is deprecated. With `Scope` parameters, the expansion declares ordinary locals and binds them into the loop body.[23][24]

```jai
it := (slot & bit) != 0;
it_index := base_index + i;
#scope_bind(iterators)(it, it_index);
#insert,scope(body_scope) body;
```

## Loop controls

`break`, `continue` and `remove` in the loop body refer to the loops of the expansion. An expansion with nested loops, or with no loop of its own, replaces them by passing named arguments to `#insert` in parentheses before the code value.[25][26]

```jai
#insert (break = {break bucket;}, remove = {bucket.occupied[i]=false; bucket.count-=1;}) body;
```

## Named expansions

A loop can select a differently named expansion, as `for :children joint` selects `children`. An expansion that walks a list of children can advance with deferred statements, so that `continue` in the body does not skip the step.[27]

```jai
defer current = current.next_sibling;
defer it_index += 1;
```

## Iterator scope

The names a `for` loop declares live in a scope between the loop body and the surrounding scope.[28][29]

An inner loop's `it` and `it_index` shadow those of an outer loop, including in loops written by a `for` macro.[30]

`for` has no other iteration protocol: procedures named `iterator_make` or `iterator_next` are not called.

## Errors

If no expansion is visible for the iterated value, the compiler reports an error.[4][31]

[1]: @jblow-2022-12-21-programming-language-q-december-2022 1:31:41
[2]: @jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae 4:38:04
[3]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 1:34:40
[4]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 2:44:06
[5]: @jblow-2019-08-18-compiler-q-macros-iteration 0:54:55
[6]: @jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics 6:00:12
[7]: @jblow-stream-2019-10-01-compiler-demo-macros-iteration 1:59:49
[8]: @jblow-2019-08-18-compiler-q-macros-iteration 0:37:09
[9]: @nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros 0:11:48
[10]: @corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel
[11]: @jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae 4:13:52
[12]: @shadowcurse/tempest src/main.jai:760
[13]: @tsoding-daily-2022-06-27-custom-hot-reloading-jai 1:04:12
[14]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 1:24:39
[15]: @hn-2023-09-03-focus-simple-fast-text-editor-written-37369114
[16]: @jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game 4:12:02
[17]: @jblow-stream-2019-09-04-compiler-pro-gramming 3:03:14
[18]: @jblow-stream-2019-09-04-compiler-pro-gramming 1:10:52
[19]: @nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros 0:17:02
[20]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 0:38:14
[21]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:40:21
[22]: @jblow-2019-08-18-compiler-q-macros-iteration 0:24:17
[23]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:37:57
[24]: @corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails
[25]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him 2:05:25
[26]: @jblow-stream-2019-09-04-compiler-pro-gramming 5:09:47
[27]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:20:42
[28]: @jblow-stream-2019-09-04-compiler-pro-gramming 1:50:14
[29]: @jblow-stream-2019-10-01-game-pro-gramming 1:47:57
[30]: @jblow-stream-2019-09-04-compiler-pro-gramming 2:26:51
[31]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 0:29:12
