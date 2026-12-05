# Procedure overloading

Overloaded procedures, overload sets and how a call picks one.

## Overloading

Procedures that share a name but differ in argument types form overloads of that name, and the language permits procedures to be overloaded. [@tsoding-daily-2022-06-21-trying-jai-language-first-time, 0:33:52] [@jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite, 0:23:17]

## Overload sets

A set of overloads maps one name onto a group of procedures. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:11:27]

Only procedures may belong to an overload. [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 0:35:35]

Only constant procedures may be overloaded; overloads must be constant, and a declaration attached to an overload set is required to be constant. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:37:48] [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 3:13:16] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 0:09:02]

A variable typed as a group of overloaded procedures cannot be instantiated. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 0:09:02]

An overload set has a type that is distinct from a procedure type, because one name can denote any of its members. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 2:38:49]

Taken alone, an overload set type does not supply enough information for type checking. [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 3:25:46]

## Declarations and scope

A new global declaration whose value is overloadable joins the existing declaration as an overload, and otherwise it is a redeclaration. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:45:31]

Overloads work in every scope. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 1:04:10]

Different namespaces may hold different mixtures of overloads for the same name. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 1:47:28]

Within a scope, declarations sharing a name are gathered into a group of overloads, and the first declaration in that group acts as its header. [@jblow-2018-05-27-scope-speedup-part-1, 0:49:12]

Every declaration heads its own overload list. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 1:58:27]

When two declarations are equal, the existing declaration is kept and no overload set is formed. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 0:28:21]

Overload lists are checked for redundant entries: a procedure that appears more than once in an overload set is detected, and its repeated entries are merged. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 0:26:48] [@jblow-2018-02-05-compiler-debugging-february-3, 0:53:37]

## Overload lookup

Overload collection starts from the declaration already found, which lies in the nearest scope, and that declaration is added to the set before any declaration in an enclosing scope is considered. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:57:09] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:57:18]

From there the search moves upward through every scope visible from the current one and gathers further overloads on the way. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:24:00] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:56:54]

A library can see procedures declared at the program root, and those can change its overload resolution. [@jblow-stream-2019-01-29-libraries-discussion, 0:40:44]

## Imports and exports

Procedures with one name imported from several modules form one overload group. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:37:32]

Procedures from separately used modules can supply different overloads of one name in the same namespace without any marking. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:48:38]

An overload whose declarations come from two files is an import link. [@jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems, 1:01:50]

A module imported before a use contributes its overloads ahead of that use. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:40:55]

Exporting an overloaded declaration exports every entry in its overload list. [@jblow-stream-2019-01-29-morning-bug-fix, 0:15:53]

## Selecting an overload

### Choosing a candidate

The arguments of a call decide which overload is chosen. [@jblow-stream-2019-09-04-working-that-compiler-stuff, 1:00:43]

Candidates are told apart by the types of their input parameters. [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 2:03:05]

For each candidate, the compiler checks whether the arguments are valid for it, and candidates are type-checked to settle which overload applies. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:24:22] [@jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup, 1:55:53]

Resolution happens at compile time, so a runtime change to a value never alters which overload a call uses. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 0:38:24]

The compiler must choose one procedure from an overload set before the call to it can be made. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 1:22:11]

A candidate may be tried speculatively, and an argument that breaks its constraints rules it out. [@jblow-2016-05-21-demo-iterators-overloading-x-polymorphism, 0:50:13]

A candidate that fails to match does not stop the remaining overloads from being tried, and a type-match check may fail quietly for it. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 0:18:16] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 1:09:23]

Each overload attempt is kept isolated, so attempts do not affect one another. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 3:09:36]

### Scoring

For ordinary overloads, the chosen candidate has parameter types nearest the argument types. [@jblow-2016-05-23-discussion-iteration, 0:51:26]

Resolution selects the candidate with the best score. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 1:44:45]

Scoring takes into account the number of polymorphs and of implicit casts. [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:18]

Whether an implicit cast is recorded during matching changes how close a candidate is judged. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 3:51:55]

Selection examines the type the input expression has before any autocast, and an autocast may succeed for one candidate and fail for another. [@jblow-stream-2021-11-22-if-jackass, 0:54:01]

Where two candidates are equally near the input type, resolution has no way to choose between them. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 3:51:51]

### Polymorphs

At every call site, polymorph resolution measures how closely a polymorphic overload fits. [@jblow-stream-2023-09-17-delivering-value-people, 0:18:29]

Overload resolution returns the polymorphed procedure, which the call then uses. [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 3:11:33]

A check inside a polymorphed body cannot discard that candidate during matching; once the candidate is selected, the check raises an error instead. [@jblow-stream-2021-12-12-delivering-value-people, 0:33:23]

During speculative matching, the compiler may skip generating polymorphs that go unused in the final program. [@jblow-stream-2019-01-29-new-years-streamve-compiler-programming, 3:42:46]

### Literals

A literal passed to an overloaded procedure is type-checked at that point, and that check decides whether the overload accepts it. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 0:18:36]

Matching a generalized literal against one overload can bind the literal's type, which may stop it from matching a later overload. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 1:43:33]

A numeric literal with no explicit type, such as `10`, may select the `u64` overload, although the `u16` overload also accepts it. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:32:55]

The following example shows a call to `bar` with the literal `10`. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 0:32:55]

```jai
suite_assert_equals(bar(10), 3);
```

## Locking

After a use selects one of a set's overloads, the set is locked against further additions. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:38:06] [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 0:42:39]

Overloads may be added from a metaprogram while no use has locked the set. [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 0:42:43]

Inside an enum, a name declared again may be added to an overload list. [@jblow-stream-2023-02-20-golden-monkeyfest-22, 3:14:00]

## Procedure values

A caller can select one member of an overloaded procedure and use it as a function pointer. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 0:52:55]

Passing an overloaded procedure where a lambda with a specified type is required is expected to select the member of that type. [@jblow-stream-2021-03-21-morning-compiler-programming, 4:32:48]

## Constructors

A constructor directive may name an overloaded procedure, and the entity pointer passed as the first argument selects the matching overload. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:45:33]

Constructor overload resolution does not depend on declaration order, and the procedures may sit in global scope or in a mix of scopes. [@jblow-2017-07-10-constructors-destructors, 0:23:49]

## Errors

An overload head that holds a value other than a function produces a redeclaration error. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:56:55]

An error is reported when two overloads match exactly. [@valigo-2025-10-22-advanced-jai-metaprogramming, 1:43:14]

When overload collection encounters a later-declared overload, the compiler reports an error, because that overload may be unintended. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 1:16:22]

Candidates with equal scores produce an ambiguous overload error, including two overloaded polymorphic procedures with equal scores. [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:10] [@jblow-stream-2023-03-29-programming-language-q, 0:59:59]

A polymorphic procedure and a matching non-polymorphic overload that both apply produce an overload conflict. [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 4:14:55]

A call matching several overloads is reported as an error that names the matched overloads and identifies their declarations. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:06:40] [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:39:44]

A call matching no overload produces an error, which is an overload resolution message. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 3:11:44] [@jblow-2024-09-16-compiler-q-september-2024, 0:15:47]

Before rejecting a call, the compiler tries every available overload of the name. [@jblow-stream-2020-12-03-programming, 0:26:11]

When no overload matches, the compiler can list the available overloads. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:50:50]

The error for an unmatched call also diagnoses argument type and indirection mismatches. [@jblow-stream-2022-07-24-snickerdoodle-rooibos, 1:15:19]

For anonymous struct arguments, a failed match is expected to be reported as a shortage of values. [@jblow-stream-2023-01-30-compiler-situation, 1:06:08]

When an overloaded operator cannot be resolved, the compiler lists its matching candidates with their source locations. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:41:53]

A match may carry an informational message. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:45:20]
