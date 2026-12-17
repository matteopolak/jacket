# Procedure overloading

Overloaded procedures, overload sets and how a call picks one.

## Overloaded procedures

Procedures can share a name, and a name shared this way is overloaded. The input parameters tell one overload from another, so overloads differ by their argument types. A name bound by overloading denotes a set of procedure values rather than a single value. Whether overload symbols are mangled in the output is an implementation detail. [@jblow-stream-2021-06-07-editing-text-files-2, 0:51:55] [@jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite, 0:23:17] [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:03:05] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:11:27] [@jblow-stream-2021-03-21-compiler-programming-polymorphisthmus-2, 1:46:51]

## Where overloads may be declared

Overloads are permitted in every scope, but only procedures may be overloads. A non-constant declaration is rejected when it is part of an overload, so overloaded declarations must be constant. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope, 1:04:10] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:11:41] [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 0:35:35] [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:37:48] [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 0:34:32]

## Overload lists and declarations

Each declaration holds a list of its overloads, and every declaration is the first entry of its own list. Declarations with matching names in one scope can be placed together as overloads, and the first of them acts as the header for that group. [@jblow-2018-06-01-livestream-early-morning-bug-fixes-30, 0:13:22] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 1:58:27] [@jblow-2018-05-27-scope-speedup-part-1, 0:49:12]

A declaration added to global scope under the name of an existing declaration overloads it when the value can be overloaded. Otherwise, it is a redeclaration error. An overload head that holds something other than a procedure is also reported as a redeclaration. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:45:31] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:56:55]

Identical entries in one overload list are an error. A non-procedure declaration placed in an overload list is an error. The compiler also checks an overload list for redundant entries. [@valigo-2025-10-22-advanced-jai-metaprogramming, 1:43:14] [@jblow-2018-02-05-compiler-debugging-february-3, 0:53:37] [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 1:36:18]

When several imported modules define functions under one name, those functions form a single overload group. Modules used by a program can contribute separate overloads of one name to a shared namespace, with no explicit marking needed. Inside an enum, a repeated name can end up in an overload list. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:37:32] [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:48:38] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 1:47:28] [@jblow-stream-2023-02-20-golden-monkeyfest-22, 3:14:00]

### Adding overloads, locking and export

Once a call has selected an overload from a set, the compiler locks the set and rejects further additions to it. A metaprogram may add overloads to a set only before a use has locked that set. Importing a module ahead of a call lets its overloads be added before that call. Code generated after the initial setup may be unable to add an overload to a set that is already in use. Exporting an overloaded declaration exports every entry of its overload list. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:38:06] [@jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white, 1:01:52] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 1:51:32] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:40:55] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 1:54:38] [@jblow-stream-2019-01-29-morning-bug-fix, 0:15:53]

## Overload sets

The type of an overloaded name is a dedicated overload type instead of a procedure type, since the name may refer to any of its procedures. On its own, an overload type gives too little information for type checking. A variable typed as an overload set cannot be instantiated. A declaration that refers to an overload set has to be constant. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:38:49] [@jblow-stream-2020-12-04-more-kompilerkleanup, 0:21:03] [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 3:25:46] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 0:09:02] [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 3:13:16]

A call through an overloaded name must select one specific procedure before that procedure can be called. Where a procedure of a given type is required, passing an overloaded procedure is expected to make resolution pick the procedure of that type. The compiler replaces the identifier's overload set with the single selected overload during resolution. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:22:11] [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 0:52:55] [@jblow-stream-2021-03-21-morning-compiler-programming, 4:32:48] [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 2:41:26]

## Overload resolution

A call is resolved by trying each candidate and choosing the candidate that matches its arguments. Selection is static: a value that changes while the program runs does not alter which overload a call binds to. [@software-unscripted-2025-11-15-jonathan-blow-programming-language-design, 0:08:42] [@jblow-stream-2019-09-04-working-that-compiler-stuff, 1:00:43] [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 0:38:24]

### Candidate collection

Resolution starts from the declaration that the lookup has already found, which lies in the nearest scope. The search then covers every scope visible from the call, so a module whose declarations are visible from the call can contribute overloads. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:56:54] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:57:18] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:24:00]

A call is rejected when the overloads it could use are declared later in its own scope. An error is reported when collection encounters a later-declared overload that may not have been meant. [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:11:33] [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 1:16:22]

### Candidate checking

For each candidate, the compiler checks whether the call's arguments are valid for that overload, which requires its own argument sorting and type check. A candidate whose type match fails is rejected silently, and a rejected candidate does not stop the remaining overloads from being tried. Attempts to match different overloads are kept isolated from one another. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:24:22] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 0:14:19] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 1:09:23] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 0:18:16] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 3:09:36]

A literal argument must be type checked when it arrives at an overloaded procedure, since that check settles whether the candidate is valid. Matching a generalized literal against one overload can fix the literal's type, after which later overloads fail to match. Selection uses the type of the input expression before any autocast, and an autocast may succeed for one overload and fail for another. A candidate may be checked speculatively, and that check can show that an integer argument does not satisfy the candidate's constraints. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 0:18:36] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 1:43:33] [@jblow-stream-2021-11-22-if-jackass-pqn48jobcum, 0:54:01] [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:50:13]

An untyped numeric literal may select the overload that takes `u64`, even when the same literal also fits the overload that takes `u16`. The example below asserts that `bar(10)` gives 3. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:32:55]

```jai
suite_assert_equals(bar(10), 3);
```

### Scoring

A candidate's score depends on how many polymorphs and how many implicit casts it involves, and the compiler selects the candidate with the best score. Polymorph resolution is run at each call site to measure how well an overload fits. When two candidates are equally close, resolution cannot choose between them. [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:18] [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 1:44:45] [@jblow-stream-2023-09-17-delivering-value-people, 0:18:29] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 3:51:51]

Two polymorphic procedures with equal scores produce an ambiguous overload error. The ambiguity is reported even when one tied candidate seems narrower when the argument is an array. When a polymorphic procedure and a non-polymorphic overload both apply, the non-polymorphic one is chosen. A procedure whose parameter gives a polymorphic type a shape, such as `*Signal($T)`, ranks by conversion cost like a non-polymorphic one: an argument that matches it without a conversion beats a candidate that needs one, such as `*void`, and it loses only a tie to a non-polymorphic overload. A bare `$T` parameter loses to a non-polymorphic overload that needs only a mild conversion, such as widening. [@jblow-stream-2023-03-29-programming-language-q, 0:59:59] [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:10] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 4:14:55]

### Polymorphic overloads

Overload resolution returns the polymorphed procedure so that the actual call can use it. Checks inside a polymorphic body run after polymorphing, so they cannot reject that overload during resolution, and they report an error afterward if the overload matches. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:46:34] [@jblow-stream-2023-06-28-programming-language-user-q, 1:55:52] [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 3:11:33] [@jblow-stream-2021-12-12-delivering-value-people, 0:33:23]

### Failure

The compiler type-checks each candidate to determine the overload to use. If no overload matches a call, the compiler reports an error. If more than one overload matches, the compiler reports an ambiguity error that identifies the matched overloads. When an overloaded operator cannot be resolved, the compiler lists the matching candidates with their source locations. [@jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup, 1:55:53] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 3:11:44] [@jblow-stream-2020-12-03-programming, 0:26:11] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:06:40] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:39:44] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:41:53]

## Constructor overloads

A constructor call may resolve among overloads. Resolution among constructor overloads is independent of declaration order, and the candidates may sit in global scope or in a mix of scopes. [@jblow-2017-07-10-constructors-destructors, 0:23:49] [@jblow-stream-2019-01-29-compiler-debugging-simplification-8, 0:37:53]

A constructor directive may name an overloaded procedure, and the entity pointer passed in first position selects the matching overload. A constructor may also resolve by its arguments when an overload has a struct pointer in first position. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:45:33] [@jblow-2017-07-10-constructors-destructors, 0:23:29]

## Integer constants next to a float overload

An argument made of integer literals and constant names (`SCALE * 2`) stays an integer when one candidate takes a float and another takes integers, so the integer candidate can match it. An argument with a float literal in it (`n * 14.0`) still asks for the float type.

## `#code` arguments and procedure-typed candidates

A `#code` literal fits only a `Code` parameter. A candidate that takes a procedure type at that position is skipped, wherever it is declared among the overloads.
