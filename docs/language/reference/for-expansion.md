# for_expansion and iterator macros

`for_expansion` macros, iterator names and loop controls.

## Definition and naming

A `for_expansion` takes the form of a macro rather than an ordinary function, so the loop body is converted into code placed within the loop and no function is called. [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 4:38:04] [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 4:12:02]

Iteration over a custom type uses a macro whose default name is `for_expansion`, and a `for` loop looks for a definition with that name when no other name is supplied. [@jblow-2019-08-18-compiler-demo-macros-iteration, 0:45:01] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 2:44:06]

The name `for_expansion` is not mandatory, and it is not a reserved word, so it may name something else, including a macro that takes different arguments. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:54:55] [@jblow-stream-2021-03-22-crank-session-implementing-bit-intrinsics, 6:00:12]

## Parameters

A `for_expansion` macro takes two `Scope` parameters after `body` and `flags`, conventionally named `iterators` and `body_scope`, and written on one line its parameter list is `(array: *$T/NSArray, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope)`. [@corpus-commits-2026-12-04-update-big-jai-version-kevinw-peel]

The iterated value's type, which is the first parameter, may be supplied by value. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:29:12]

The compiler also looks for a pointer-taking variant of that parameter, and auto-dereference lets a by-value argument match it. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:29:12]

When a `for` macro receives an identifier, the compiler passes it by pointer, so the macro gets a pointer and not the code itself. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:59:50]

Access to identifiers in a `for_expansion` is governed by its own rules, separate from those of ordinary macros. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 0:25:32]

## Selection

A `for_expansion` is picked by ordinary function overload resolution, and the type of the iterated value counts as the first argument. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:10:39] [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:59:49]

When macros compete, the implicit conversion to `code` and the casting distance decide the ranking, and a closer type match can prevail. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:37:09]

## Body insertion

The body of a `for_expansion` is inserted and invoked with `#insert body()`. [@jblow-stream-2019-09-04-compiler-pro-gramming, 3:03:14]

```jai
#insert body()
```

Inserting `body` seems to put its code in a separate scope, unlike other inserted code. [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 1:10:39]

## Loop variables

An expansion can declare `it` and `it_index` ahead of `#insert body;` inside a `while` loop, and the body can use both. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:37:57]

```jai
it := (slot & bit) != 0;
it_index := base_index + i;
#insert body;
```

Declarations named `it` or `it_index` are specially renamed so that they match the loop variables. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:38:14]

The names `it` and `it_index` can be referenced at the expansion site, and outside it they only take effect when written with backticks. [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid, 2:40:21]

The compiler also accepts the backtick style, in which `it` and `it_index` are declared before `#insert body`, next to the `Scope` form. [@corpus-commits-2026-12-04-support-jai-version-first-class-scopes-hgranthorner-jails]

A `for_expansion` may rename a variable introduced by its own declaration. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:24:17]

## Iterator blocks and scopes

A loop always has an iterator block, and declarations for it are added only when needed. [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 1:49:44] [@jblow-stream-2019-09-04-compiler-pro-gramming, 1:21:39]

Iterator declarations join the iterator block only once the typer is entered. [@jblow-stream-2019-09-04-compiler-pro-gramming, 1:51:23]

The compiler may create iterator declarations that belong to no scope, and a macro-expanded loop may keep such vestigial declarations. [@jblow-stream-2019-09-04-compiler-pro-gramming, 1:26:40] [@jblow-stream-2019-09-04-compiler-pro-gramming, 1:50:14]

Iterator declarations of a `for` loop sit in a scope between the loop body's scope and the enclosing scope. [@jblow-stream-2019-10-01-game-pro-gramming, 1:47:57]

The body of a `for_expansion` is not pushed as the parent of an iterator block. [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 2:33:35]

A `for` macro may hoist its iterator and index variables into the enclosing scope, which lets an outer loop reach them. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 1:54:06]

Index iterators of nested `for` macros shadow those of outer loops, because each sits at a different scope level. [@jblow-stream-2019-09-04-compiler-pro-gramming, 2:26:51]

Type inference may run three times on a block nested inside a `for` loop expansion. [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 0:10:33]

## Loop controls

An `#insert body` call may pass a replacement for `break`. [@jblow-stream-2019-09-04-compiler-pro-gramming, 5:09:47]

```jai
#insert body(break=(break bucket;), remove={bucket.occupied[i]=false; bucket.count-=1;});
```

## Custom iterators

A custom iterator can replace the default iterator that a `for` loop uses. [@jblow-stream-2020-07-23-programming-ocean-antics, 0:15:49]

A `for` loop can rely on user-defined functions that build an iterator, move it forward, and fetch its current value. [@jblow-stream-2019-09-04-compiler-pro-gramming, 0:05:53]

A custom iterator can be written as a polymorphic struct that refers to a data structure and exposes a different iterator. [@jblow-2016-05-21-q-iterators-overloading-x-polymorphism, 0:14:29]

A `for` loop over a struct that uses a custom iterator starts with a preamble that calls `iterator_make`. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 0:29:34]

Loop-condition code calls `iterator_get_value` and exits when the value it returns is invalid. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 0:29:34]

Handling that is specific to iterators starts only once the iterator has been set. [@jblow-2017-12-20-compiler-debugging-simplification-nov-27-c, 2:11:44]

Custom iterator code that adds statements to the front of the statement array has to call `add statement`. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 0:56:01]

The iterator implementation decides how a collection responds to changes made during iteration. [@jblow-2016-05-21-q-iterators-overloading-x-polymorphism, 0:33:29]

## Iterator names

The iterator of a `for` loop may be named in the loop header. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37369114]

```jai
for foo: VALUES { ... }
```

The compiler does not pass the requested iterator name, such as `s`, into the expansion macro. [@jblow-stream-2019-09-04-compiler-pro-gramming, 2:27:34]

## Loop forms

Compile-time values such as `reverse` can decide which code a `for_expansion` generates. [@nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros, 0:17:02]

A table made iterable by a custom `for_expansion` is looped over with the form below. [@tsoding-daily-2022-06-27-custom-hot-reloading-jai, 1:04:16] [@tsoding-daily-2022-06-27-custom-hot-reloading-jai, 1:04:12]

```jai
for table;
```

A hash table can be traversed with a `for_expansion`. [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 1:24:39]

Children of a joint can be traversed with the form below. [@jblow-stream-2022-07-31-value-go-brrrrrrr, 1:20:42]

```jai
for :children it, it_index : skeleton_joint
```

Iteration over a joint's children moves along the child chain by assigning `current.next_sibling`, and `it_index` is incremented once per child. [@jblow-stream-2022-07-31-value-go-brrrrrrr, 1:20:42]

```jai
defer current = current.next_sibling;
defer it_index += 1;
```

## Errors

Applying a type restriction to a non-struct source type inside `for_expansion` is reported as an error. [@jblow-stream-2019-09-04-compiler-pro-gramming-d6ajle5j5ae, 4:13:52]

A `for` loop over a value with no matching `for_expansion` produces a compile error. [@nuno-afonso-2020-01-29-joy-programming-jai-part-9-macros, 0:11:48]

The compiler reports an error when an iterator declaration is not tied to a statement. [@jblow-stream-2019-09-04-compiler-pro-gramming-mt6es5ecxtc, 1:15:36]

Incorrect expansion code that has no loop of its own and leaves loop controls unmapped may cause an infinite loop. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25]

A type mismatch error results when an `iterator_next` call in a custom iterator selects an overload meant for another iterator type. [@jblow-2016-05-21-q-iterators-overloading-x-polymorphism, 0:27:36]

If an `iterator_next` call fits none of the candidate overloads, the compiler reports that it matches no possible overload. [@jblow-2016-05-21-q-iterators-overloading-x-polymorphism, 0:28:11]
