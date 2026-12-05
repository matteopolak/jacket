# Procedure overloading

Overloaded procedures, overload sets and how a call picks one.

## Overload sets

An overload set binds one name to several values, and each value is a procedure. Several procedures can be declared under the same name with different argument types. Overloads are told apart by their input parameters. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:11:27] [@jblow-stream-2021-06-07-editing-text-files-2, 0:51:55] [@jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite, 0:23:17] [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:03:05]

## Declarations

Only constant procedures may be overloaded, so a non-constant declaration cannot take part in an overload and the compiler refuses it. An overload list that contains anything other than a procedure is an error. When the head of an overload is something other than a function, the compiler reports a redeclaration. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:37:48] [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 0:34:32] [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 1:36:18] [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 0:35:35] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:56:55]

A declaration placed in the global namespace joins an existing one as an overload when the value can be overloaded. Otherwise the result is a redeclaration. Inside an enum, a repeated name may end up in an overload list. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:45:31] [@jblow-stream-2023-02-20-golden-monkeyfest-22, 3:14:00]

## Validation

Two identical overloads produce an error. During type checking, the compiler compares each overload against the others to find redundant ones, and it checks each overload list for redundant entries. [@valigo-2025-10-22-advanced-jai-metaprogramming, 1:43:14] [@jblow-2018-02-05-compiler-debugging-february-3, 0:53:37] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 1:49:00]

## Modules and export

Same-named functions imported from several modules form one overload group. Overloads of one name that come from different used modules may coexist in a single namespace without an `overload` marker. When an overloaded declaration is exported, every entry in its overload list is exported. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:37:32] [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:48:38] [@jblow-stream-2019-01-29-morning-bug-fix, 0:15:53]

## Scope and collection

When a call names a procedure that has overloads, the compiler starts with the declaration it has already found, which always lies in the nearest scope. It adds that declaration to the overload set, then looks upward through the enclosing scopes for other overloads. A declaration is the first entry of its own overload list. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:57:09] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:56:54] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:57:18] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 1:58:27]

The search covers every scope that is visible from the current one. Overloads may exist in different mixtures across namespaces and work in every scope. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:24:00] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 1:47:28] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 1:04:10]

## Overload resolution

A call selects its overload using the arguments of the call. The compiler tries each candidate in turn and keeps the one whose parameters accept the call. Argument sorting and type checking are performed for every candidate. A candidate that does not match is rejected without an error and does not stop the remaining candidates from being tried. Each attempt is kept isolated, so one attempt does not affect another. [@jblow-stream-2019-09-04-working-that-compiler-stuff, 1:00:43] [@software-unscripted-2025-11-15-jonathan-blow-programming-language-design, 0:08:42] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 0:14:19] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 1:09:23] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 0:18:16] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 3:09:36]

Selection is static, so a value that changes while the program runs leaves the chosen procedure unchanged. The compiler must pick one specific procedure out of the set before the call can be made. Resolution hands back the polymorphed procedure for the actual call. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 0:38:24] [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:22:11] [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 3:11:33]

### Scoring and ties

A candidate is scored by how many polymorphs and implicit casts it requires. The candidate with the best score is selected. When two candidates have equal scores, the compiler can report an ambiguous overload, even if one of them accepts an array more specifically. Two candidates at the same distance from the input type leave the compiler unable to pick one. [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:18] [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 1:44:45] [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:10] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 3:51:51]

The type used to select an overload is the type of the input expression before any autocast is applied. Whether an autocast succeeds may differ from one candidate to another. [@jblow-stream-2021-11-22-if-jackass-pqn48jobcum, 0:54:01]

### Literal arguments

Passing a literal to an overloaded procedure requires the compiler to type check that literal against each overload, to decide whether the overload is valid. An untyped numeric literal can select a wider parameter, so it may select a `u64` overload even though a `u16` overload also accepts it. Comparing a generalized literal with an overload may fix the literal's type, so a later overload can fail to match it. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 0:18:36] [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:32:55] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 1:43:33]

```jai
suite_assert_equals(bar(10), 3);
```

### Polymorphic overloads

Polymorphic procedures and overloading are compatible. At every call site, the compiler performs polymorph matching to measure how well a polymorphic overload fits. A polymorphic procedure and a non-polymorphic overload that both match produce an overload conflict. Two polymorphic overloads with equal scores are reported as ambiguous. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:46:34] [@jblow-stream-2023-06-28-programming-language-user-q, 1:55:52] [@jblow-stream-2023-09-17-delivering-value-people, 0:18:29] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 4:14:55] [@jblow-stream-2023-03-29-programming-language-q, 0:59:59]

A check in a procedure body that runs after polymorphing cannot remove that procedure from the candidates during overload resolution. If the procedure otherwise matches, the check produces its error afterward. Constraints on a candidate can be tested by running it speculatively. [@jblow-stream-2021-12-12-delivering-value-people, 0:33:23] [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:50:13]

## Overload values and locking

The type of an overload is distinct from any procedure type, since the overload can stand for any of its procedures. Any declaration tied to an overload set has to be a constant, and a variable of overload-set type cannot be created. Knowing only that a value has an overload set type is too little information to type check it. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:38:49] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 0:09:02] [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 3:25:46]

A caller can select a particular overload and turn it into a function pointer. If an overloaded procedure is supplied wherever a lambda with a particular signature is required, resolution is expected to choose the matching procedure. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 0:52:55] [@jblow-stream-2021-03-21-morning-compiler-programming, 4:32:48]

Once a use selects a procedure from an overload set, the set is locked and no further procedures can be added to it. Before that point, a metaprogram may add overloads to the set. [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 1:51:32] [@jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white, 1:01:52] [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 0:42:39] [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 0:42:43]

## Constructor overloads

A constructor directive can name a procedure that has overloads, and the entity pointer passed as the first argument selects the matching overload. Declaration order does not affect constructor overload resolution, and the procedures can appear in the global scope or in mixed scopes. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:45:33] [@jblow-stream-2019-01-29-compiler-debugging-simplification-8, 0:37:53] [@jblow-2017-07-10-constructors-destructors, 0:23:49]

## Errors

A call that matches no overload is an error. When a call fails, the compiler also reports the possible overloads and identifies mismatches in argument types or indirection. [@jblow-2023-03-14-compiler-q-march-4-2023, 1:50:50] [@jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream, 2:04:16] [@jblow-stream-2022-07-24-snickerdoodle-rooibos, 1:15:19]

A call that matches more than one overload is an error, and the compiler reports the ambiguity and lists the matched declarations. For an overloaded operator that cannot be resolved, the compiler reports the candidate overloads with their source locations. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:06:40] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:39:44] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:41:53]

A call is rejected when the overloads it would use appear after the call in the same scope. If overload collection finds such a later overload, the compiler reports an error, since the overload may be unintentional. [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:11:33] [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 1:16:22]
