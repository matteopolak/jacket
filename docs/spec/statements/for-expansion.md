# for_expansion and iterator macros

`for_expansion` macros, iterator names and loop controls.

## Definition

A for expansion is a special macro through which a `for` loop interacts with the value it iterates, and it is implemented as a macro rather than a function. When a `for` loop looks for a custom definition, the compiler looks up a `for_expansion` definition unless the loop supplies another name. The definition does not have to carry that name: `for_expansion` is not a reserved word, so it can name another entity, such as a macro with different arguments.[1][2][3][4][5][6]

## Overload resolution

Overload resolution for the expansion works as it does for ordinary functions, and the iterated value's type counts as the first parameter. For macro overloads, the implicit cast to `code` and its casting distance are taken into account, so a closer match is preferred.[7][8][9]

## Signature

The first parameter of a `for_expansion` macro is the iterated value, and it may be passed by value. The compiler also looks for expansions that take it by pointer, and auto-dereference makes such expansions callable with a value. Two `Scope` parameters follow `body: Code` and `flags: For_Flags`, conventionally named `iterators` and `body_scope`. Written on one line, the signature is `(array: *$T/NSArray, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope)`.[10][7][11] When a type has expansions for both the value and the pointer, a loop over a variable or member uses the pointer one, and a loop over a value with no address, such as a call's result, uses the by-value one.[12]

## Loop syntax

A `for` loop over a table can take the form `for table;` when a for expansion handles the table. A for expansion can also iterate over a hash table. A `for` loop can name its iterator with a colon after the name.[13][14][15]

```jai
for foo: VALUES { ... }
```

## Loop body insertion

The expanded body becomes code that is part of the loop, rather than the result of an automatic function call. A `for_expansion` macro inserts its loop body with `#insert body;`.[16][17]

```jai
#insert body;
```

A `for` loop over a custom type is turned directly into the expansion, with no scope placed around the call. The expansion may also choose different generated code at compile time from a value passed to it. A for expansion copies the array when it is called.[18][19][20]

## Named iteration variables

A for expansion renames declarations named `it` or `it_index` so that they correspond to the loop variables. Names such as `it` and `it_index` exist at the expansion site, and outside the expansion they are not known by those names unless the backtick notation is used. An expansion may also rename a variable introduced by its own declaration.[21][22][23]

The compiler still accepts the backtick form alongside the form that uses `Scope` parameters. An expansion can define `it` and `it_index` before a `while` loop and use them in the loop body.[24][25]

```jai
it := (slot & bit) != 0;
it_index := base_index + i;
#insert body;
```

## Loop controls

Code in a `for_expansion` that contains no loop and does not map the loop controls can cause an infinite loop. Replacements for loop controls are passed to `#insert` as named arguments, written in parentheses before the code value.[26][27]

```jai
#insert (break = {break bucket;}, remove = {bucket.occupied[i]=false; bucket.count-=1;}) body;
```

## Joint children

A for expansion can iterate over the children of a joint with `:children`, naming the child and its index as `it` and `it_index`. Iteration over joint children advances through the child chain by a deferred assignment, and `it_index` is incremented once for each child.[28]

```jai
defer current = current.next_sibling;
defer it_index += 1;
```

## Iterator blocks and scope

Each `for` loop has an iterator block. Iterator declarations are added to that block only when the compiler enters the typer, and a macro-expanded loop can keep vestigial iterator declarations that are not added to any scope. Iterator declarations in a `for` loop live in a scope between the body scope and the parent scope. The body of a for expansion is not pushed as the parent of the iterator block.[29][30][31][32][33]

A for-loop expansion can lift the iterator and index variables into the parent scope, so the outer loop can access them. Nested `for` macro index iterators shadow outer iterators because they sit at different scope levels.[34][35]

## Custom iterators

A custom iterator is a set of user-defined functions that create an iterator, advance it, and retrieve its current value. A custom iterator can replace the default iterator that a `for` loop uses. A custom iterator can be implemented by wrapping a data structure in a polymorphic struct that points to it and supplies a different iterator.[36][37][38]

When a `for` loop iterates over a struct with a custom iterator, the compiler inserts a preamble that calls `iterator_make`. The loop condition calls `iterator_get_value` and breaks when the value is invalid. How a collection handles modifications made during iteration is determined by the iterator implementation.[39][40]

## Errors

If no expansion is defined for the iterated value, the compiler reports an error. A type restriction applied to a source type that is not a struct is an error. The compiler reports an error when an iterator declaration is not tied to a statement.[4][41][42]

If a call to `iterator_next` matches none of the available overloads, the compiler reports that no possible overload matches. If it resolves to an overload for a different iterator type, the compiler reports a type mismatch.[43][44]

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
[20]: @jblow-stream-2020-06-22-metaprogramming-soa-stuff 2:58:54
[21]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 0:38:14
[22]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:40:21
[23]: @jblow-2019-08-18-compiler-q-macros-iteration 0:24:17
[24]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 2:37:57
[25]: @corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails
[26]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him 2:05:25
[27]: @jblow-stream-2019-09-04-compiler-pro-gramming 5:09:47
[28]: @jblow-stream-2022-07-31-value-go-brrrrrrr 1:20:42
[29]: @jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae 1:49:44
[30]: @jblow-stream-2019-09-04-compiler-pro-gramming 1:51:23
[31]: @jblow-stream-2019-09-04-compiler-pro-gramming 1:50:14
[32]: @jblow-stream-2019-10-01-game-pro-gramming 1:47:57
[33]: @jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae 2:33:35
[34]: @jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs 1:54:06
[35]: @jblow-stream-2019-09-04-compiler-pro-gramming 2:26:51
[36]: @jblow-stream-2019-09-04-compiler-pro-gramming 0:05:53
[37]: @jblow-stream-2020-07-23-programming-ocean-antics 0:15:49
[38]: @jblow-2016-05-21-q-iterators-overloading-x-polymorphism 0:14:29
[39]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 0:29:34
[40]: @jblow-2016-05-21-q-iterators-overloading-x-polymorphism 0:33:29
[41]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 0:29:12
[42]: @jblow-stream-2019-09-04-compiler-pro-gramming-mt6es5ecxtc 1:15:36
[43]: @jblow-2016-05-21-q-iterators-overloading-x-polymorphism 0:28:11
[44]: @jblow-2016-05-21-q-iterators-overloading-x-polymorphism 0:27:36
