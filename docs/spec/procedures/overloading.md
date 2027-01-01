# Procedure overloading

Overloaded procedures, overload sets and how a call picks one.

## Overloaded procedures

Procedures can share a name, and a name shared this way is overloaded. The input parameters tell one overload from another, so overloads differ by their argument types. An overloaded name denotes a set of procedure values rather than a single value.[1][2][3][4]

## Where overloads may be declared

Overloads are permitted in every scope, but only procedures may be overloads, so overloaded declarations must be constant.[5][6][7][8][9]

## Overload lists

Declarations with the same name in one scope form an overload set.[10][11]

A declaration added to global scope under the name of an existing declaration overloads it when the value can be overloaded. Otherwise, it is a redeclaration error. An overload head that holds something other than a procedure is also reported as a redeclaration.[12][13]

Two overloads with identical parameter types are an error, and so is a non-procedure declaration in an overload set.[14][15][16]

When several imported modules define procedures under one name, those procedures form a single overload set, with no marking needed.[17][18][19]

### Adding overloads, locking and export

Once a call has selected an overload from a set, the compiler locks the set and rejects further additions to it. A metaprogram may add overloads to a set only before a use has locked that set. Importing a module ahead of a call lets its overloads be added before that call. Code generated after the initial setup may be unable to add an overload to a set that is already in use. Exporting an overloaded declaration exports every entry of its overload list.[20][21][22][23][24][25]

## Overload sets

An overloaded name has no single procedure type. Using it where no type is expected, as in `p := f;`, is an error, and where a procedure type is expected, the overload of that type is chosen. A declaration that refers to an overload set must be constant.[26][27][28][29][30][31][32]

## Overload resolution

A call is resolved by trying each candidate and choosing the candidate that matches its arguments. Selection is static: a value that changes while the program runs does not alter which overload a call binds to.[33][34][35]

### Candidate collection

Resolution starts from the declaration that name lookup finds, which lies in the nearest scope. The search then covers every scope visible from the call, so a module whose declarations are visible there can contribute overloads.[36][37][38]

In an imperative scope, such as a procedure body, a call is rejected when it can already use one overload and another is declared later in that body. Overloads that are all declared below the call are an ordinary forward reference, and at file scope the order of declarations does not matter. An error is reported when collection encounters a later-declared overload that may not have been meant.[39][40]

### Candidate checking

For each candidate, the compiler sorts the arguments and type checks them against that overload. A candidate that fails is rejected silently, and the remaining overloads are still tried, each independently of the others.[33][41][42][43][44][45]

A literal argument is type checked against each candidate, since that check settles whether the candidate is valid: `.HERO` does not match a parameter whose enum has no `HERO`. Selection uses the type of the argument expression before any autocast, and an autocast may succeed for one overload and fail for another.[46][47][48] So `xx x` with a `float32` `x` goes to a `float32` parameter over a `float64` one, and a parameter that only the cast reaches ranks after every one that takes the value implicitly. An integer cast to a float prefers `float32`.

An untyped numeric literal goes to the overload with the tightest fit: `10` fits `u16`, so it picks that one over `u64`, and `68000` does not fit it.[49][50]

```jai
bar :: (x: u64) -> int { return 10; }
bar :: (x: u16) -> int { return 3; }

assert(bar(10) == 3);
assert(bar(68000) == 10);
```

### Scoring

A candidate's score depends on how many polymorphs and how many implicit casts it involves, and the compiler selects the candidate with the best score. Polymorph resolution is run at each call site to measure how well an overload fits. When two candidates are equally close, resolution cannot choose between them.[51][52][53][54]

Two polymorphic procedures with equal scores produce an ambiguous overload error. When a polymorphic procedure and a non-polymorphic overload both apply, the non-polymorphic one is chosen. A procedure whose parameter gives a polymorphic type a shape, such as `*Signal($T)`, ranks by conversion cost like a non-polymorphic one: an argument that matches it without a conversion beats a candidate that needs one, such as `*void`, and it loses only a tie to a non-polymorphic overload. A bare `$T` parameter loses to a non-polymorphic overload that needs only a mild conversion, such as widening.[55][56]

### Polymorphic overloads

Overload resolution returns the polymorphed procedure so that the actual call can use it. Checks inside a polymorphic body run after polymorphing, so they cannot reject that overload during resolution, and they report an error afterward if the overload matches.[57][58][59][60]

### Failure

If no overload matches a call, the compiler reports an error. If more than one matches equally well, it reports an ambiguity that identifies the matched overloads. When an overloaded operator cannot be resolved, the compiler lists the candidates with their source locations.[61][62][63][64][65][66]

## Integer constants next to a float overload

An argument made of integer literals and constant names (`SCALE * 2`) stays an integer when one candidate takes a float and another takes integers, so the integer candidate can match it. An argument with a float literal in it (`n * 14.0`) still asks for the float type.

## `#code` arguments and procedure-typed candidates

A `#code` literal fits only a `Code` parameter. A candidate that takes a procedure type at that position is skipped, wherever it is declared among the overloads.

[1]: @jblow-stream-2021-06-07-editing-text-files-2 0:51:55
[2]: @jblow-stream-2019-01-29-game-engine-programming-undo-system-rewrite 0:23:17
[3]: @valigo-2025-10-27-native-desktop-programming-immediate-mode-ui 2:03:05
[4]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:11:27
[5]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 1:04:10
[6]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:11:41
[7]: @jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems 0:35:35
[8]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 1:37:48
[9]: @jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems 0:34:32
[10]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 1:58:27
[11]: @jblow-2018-05-27-scope-speedup-part-1 0:49:12
[12]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 0:45:31
[13]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:56:55
[14]: @valigo-2025-10-22-advanced-jai-metaprogramming 1:43:14
[15]: @jblow-2018-02-05-compiler-debugging-february-3 0:53:37
[16]: @jblow-stream-2020-06-22-compiler-pro-gramming-fixing-problems 1:36:18
[17]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 1:37:32
[18]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 1:48:38
[19]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 1:47:28
[20]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 1:38:06
[21]: @jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white 1:01:52
[22]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 1:51:32
[23]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 1:40:55
[24]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 1:54:38
[25]: @jblow-stream-2019-01-29-morning-bug-fix 0:15:53
[26]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 2:38:49
[27]: @jblow-stream-2020-12-04-more-kompilerkleanup 0:21:03
[28]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 3:25:46
[29]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 0:09:02
[30]: @jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep 3:13:16
[31]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 1:22:11
[32]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 0:52:55
[33]: @software-unscripted-2025-11-15-jonathan-blow-programming-language-design 0:08:42
[34]: @jblow-stream-2019-09-04-working-that-compiler-stuff 1:00:43
[35]: @jblow-2015-08-05-demo-bounds-check-here-strings-overloading 0:38:24
[36]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:56:54
[37]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:57:18
[38]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:24:00
[39]: @jblow-stream-2019-01-29-compiler-improvement-stream 1:11:33
[40]: @jblow-stream-2019-11-06-chillaxed-compiler-working-stream 1:16:22
[41]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:24:22
[42]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 0:14:19
[43]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 1:09:23
[44]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0 0:18:16
[45]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 3:09:36
[46]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 0:18:36
[47]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 1:43:33
[48]: @jblow-stream-2021-11-22-if-jackass-pqn48jobcum 0:54:01
[49]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 0:31:26
[50]: @jblow-stream-2020-07-23-compiler-working-stuff 2:04:03
[51]: @jblow-stream-2023-03-30-highlight-programming-language-q 0:54:18
[52]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 1:44:45
[53]: @jblow-stream-2023-09-17-delivering-value-people 0:18:29
[54]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 3:51:51
[55]: @jblow-stream-2023-03-29-programming-language-q 0:59:59
[56]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 4:14:55
[57]: @jblow-2016-05-21-demo-iterators-overloading-x-polymorphism 0:46:34
[58]: @jblow-stream-2023-06-28-programming-language-user-q 1:55:52
[59]: @jblow-stream-2019-01-29-new-years-streamve-compiler-programming 3:11:33
[60]: @jblow-stream-2021-12-12-delivering-value-people 0:33:23
[61]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 1:55:53
[62]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 3:11:44
[63]: @jblow-stream-2020-12-03-programming 0:26:11
[64]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 2:06:40
[65]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 2:39:44
[66]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:41:53
