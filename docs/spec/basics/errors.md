# Errors and diagnostics

The compiler reports mistakes as errors and warnings, and a program reports its own failures by returning values.

## Compile-time errors and warnings

A compile-time error stops compilation, and no executable is produced, while a warning does not stop it. The language leaves most warnings to libraries that use metaprogramming, and metaprograms can add checks of their own.[1][2][3][4]

The compiler warns when a path through a procedure does not return a value. It also warns when a struct generates a large amount of `Type_Info` data, and reports the size in bytes, which is the size of the runtime type information and not of the struct itself. The warning suggests `#type_info_none`, which leaves out most of the data when member information is not needed.[5][6][7][8][9]

## Error messages

A diagnostic gives the file path, line and column, though the reported position is not always the place where the mistake was made.[10][11][12] An error message can be followed by notes that point at related code, such as the declaration of a struct or procedure.[13][14][15]

## Error ranges

For a unary or binary operator, the error position is on the operator token. An operator expression may have only its operator underlined, whereas a procedure call or declaration is underlined as a whole.[16][17]

## Errors reported from code

`compiler_report` reports an error and stops compilation. It takes a message and a source location, or a file name, line number, character number and message.[18][19]

With it, a metaprogram can check for errors beyond the compiler's own, such as lint rules, and abort compilation. An error raised at compile time by a metaprogram points at the line and column of the call. A metaprogram cannot rescue a type error by inserting code that would make it compile.[20][21][22][23][24]

## Undeclared identifiers

Using a name that has no declaration in scope is a compile-time error.[25][26][27][28][29][30] Nothing declares this name, so the compiler reports it:

```jai
ship_v_shot_target_angle
```

When a name is not found, the message suggests a similar name if there is one. For a file-scope placeholder that nothing filled in, the compiler looks for near-miss declarations and includes them in the report.[31][32]

A name that is not yet declared postpones compilation of the code that uses it, and when no further progress is possible, the compiler reports the names that are still undeclared.[33][34]

## Declaration order

In imperative code, the compiler detects a use that precedes its declaration. Declaring a name twice in one scope is a redeclaration error, and the message shows where the first declaration is.[35][36]

## Parse and syntax errors

Parse errors are reported for each file separately. Within a file, only the first parse error is reported, and the compiler then stops parsing that file.[37][38][39]

A missing closing parenthesis is reported when the parser finds different syntax where it expects that parenthesis. A declaration without a semicolon is reported as a missing semicolon, and when the position is known, the highlighted range ends at the declaration's last token.[40][41][42]

When an expression occupies the type position of a declaration where a constant `Type` is required, the compiler reports that a constant `Type` is needed and states the type of the expression. A missing colon or equals sign in a declaration commonly causes this error.[43][44]

## Macro expansion errors

Macros are expanded after parsing, so an error that depends on expansion is not a parse error. A syntax error in code given to a macro is reported where the parser expected the syntax, while an undeclared name appears only after expansion.[45][46] An error in code expanded from a macro is reported with the location of the macro call.[47][48][49]

## Procedure call arguments

A call that leaves out a required argument is an error whose message names the missing parameter. A call with more arguments than the procedure declares is an error too, and the message can show the declaration of the procedure.[50][51][52][53]

## Type errors

Type mistakes are reported at compile time.[54] An argument of the wrong type is a type mismatch error, and in a comma-separated assignment a mismatch is reported at the value that caused it.[55][56][57]

Accessing a member that a type does not have is an error, and so is calling a value that is not a procedure. An enum value too big for the enum's type is an error that states the value and the limit.[58][59][60][61]

Naming a polymorphic struct without its required arguments, where a type is needed, is an error. A type mismatch inside a struct literal is reported at the value.[62][63]

## Overload resolution

Trying an overload reports nothing, polymorphic overloads included, and a mismatch is reported only when every candidate fails.[64][65][66][67][68] A failed call to an overloaded procedure lists the candidate overloads with the location of each.[69][70][71][72][73]

## Polymorphic procedure errors

When an error arises inside a polymorphic procedure, the compiler adds a note naming the instantiation and the types it was solved with.[74][75] An error from solving a polymorph's parameters points at the call that asked for it.[76][77]

## Runtime errors

At run time, a failure such as an out-of-bounds index or an integer division by zero stops the program with an error, whereas a division by a constant zero is a compile-time error.[78][79]

## Internal compiler errors

The compiler can report an internal compiler error when it reaches a state it does not handle. If a crash happens during compile-time execution, the compiler reports that the fault may be in the program being compiled rather than in the compiler.[80][81][82]

## Error values

Errors are represented as values, and procedures report them by returning values rather than by exception handling. A struct can be returned to include further details about an error.[83][84][85]

## Link errors

A reference to a foreign procedure that no library defines is a link error. When a dynamic library fails to load, the report lists the chain of imports that led to it.[86][87]

## Extensions

[Error and warning extensions](../extensions/errors-extensions.md): more errors and warnings.

[1]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:36:23
[2]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:36:28
[3]: @jblow-stream-2019-01-29-compiler-work-yp3me4lzeik 0:54:38
[4]: @jblow-2018-05-31-livestream-improving-code-positions-reported 0:48:02
[5]: @jblow-stream-2019-01-29-compiler-debugging-simplification-programming 1:54:45
[6]: @jblow-stream-2021-08-26-juicing-2 1:15:44
[7]: @jblow-2019-04-05-compiler-programming-intrinsic-compare-swap 2:11:27
[8]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-yhlocm7h0ny 1:21:04
[9]: @jblow-2017-07-27-animation-control-6 0:24:35
[10]: @compiler-options-memory-2026-11-19-learning-jai-programming-episode-2 0:06:21
[11]: @compiler-options-memory-2026-11-19-learning-jai-programming-episode-2 0:05:25
[12]: @jblow-stream-2023-09-07-late-night-tired-sokoban-error-log 0:19:45
[13]: @jblow-2015-03-10-q-arguments-return-values 0:07:25
[14]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 1:50:12
[15]: @jblow-2017-06-27-polymorphism-cleanup-5 0:52:02
[16]: @jblow-stream-2019-01-29-compiler-work-improving-recent-error-message 1:09:25
[17]: @jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location 0:43:13
[18]: @jblow-stream-2020-06-22-metaprogramming-further-work-command-line 0:50:40
[19]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 1:22:36
[20]: @jblow-2017-08-04-slideshow-program 0:12:46
[21]: @jblow-stream-2021-04-16-default-metaparty 0:31:17
[22]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:19:27
[23]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:10:19
[24]: @valigo-2026-06-16-power-simplicity-jai 0:32:00
[25]: @jblow-stream-2023-07-12-treemap-viewer-part-3 2:19:19
[26]: @tsoding-daily-2021-08-19-2mpeg4yuv-part-2 1:55:22
[27]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 1:15:39
[28]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:20:00
[29]: @jblow-stream-2021-03-29-consolation-prize 0:51:17
[30]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 1:21:29
[31]: @jblow-2018-09-25-game-engine-programming-particle-debugging 1:07:18
[32]: @jblow-stream-2023-07-21-quality-craftsmanship 2:33:43
[33]: @jblow-2015-05-08-replacing-printf-part-3 0:02:33
[34]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 0:40:14
[35]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 0:42:37
[36]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:28:27
[37]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:30:57
[38]: @jblow-stream-2020-06-22-programming-discussion-making-programming 3:10:18
[39]: @jblow-2020-12-06-q-programming-language-users 2:37:00
[40]: @jblow-stream-2025-07-14-compiler-game-programming 4:09:04
[41]: @jblow-stream-2019-01-29-compiler-work-improving-recent-error-message 0:58:32
[42]: @jblow-stream-2019-01-29-compiler-work-improving-recent-error-message 0:58:46
[43]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:11:37
[44]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:13:26
[45]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 0:36:11
[46]: @jblow-2019-08-18-compiler-q-macros-iteration 0:36:06
[47]: @jblow-stream-2025-02-26-delivering-value-people 2:39:14
[48]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 0:07:50
[49]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 1:12:30
[50]: @jblow-stream-2021-03-29-consolation-prize 0:26:13
[51]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 3:09:09
[52]: @jblow-stream-2021-11-12-compiler-fixprovements 0:06:46
[53]: @jblow-stream-2021-11-12-compiler-fixprovements 0:18:06
[54]: @tsoding-daily-2025-09-01-no-gpu-graphics-near-clipping-plane 1:33:19
[55]: @jblow-stream-2022-01-28-getrect 1:09:13
[56]: @jblow-2015-03-10-arguments-return-values 0:28:23
[57]: @jblow-2015-03-10-arguments-return-values 0:46:44
[58]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 3:05:13
[59]: @jblow-stream-2025-04-06-delivering-value-playtesters 0:03:24
[60]: @jblow-stream-2021-08-02-harvey-dent-can-we-trust-him 0:56:33
[61]: @jblow-stream-2020-07-23-programming-compiler-bug-hunt 0:24:06
[62]: @jblow-stream-2021-11-01-compilers-can-compile-programs 0:32:51
[63]: @jblow-stream-2023-08-21-compiler-x9vuzatca5c 1:01:13
[64]: @jblow-stream-2019-01-29-compiler-debugging-simplification-2 1:51:30
[65]: @jblow-stream-2023-01-30-compiler-situation 0:45:44
[66]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard 0:18:15
[67]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0 0:18:23
[68]: @jblow-stream-2022-03-13-ui-situation 0:21:54
[69]: @jblow-clips-2024-10-13-jonathan-blow-function-naming 0:04:13
[70]: @jblow-stream-2019-01-29-compiler-work-using-improvements 0:24:18
[71]: @jblow-stream-2024-10-05-vrholio 0:19:52
[72]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0 1:21:39
[73]: @jblow-clips-2024-10-13-jonathan-blow-function-naming 0:04:43
[74]: @jblow-stream-2023-03-30-highlight-programming-language-q 1:02:24
[75]: @jblow-stream-2020-06-22-metaprogramming-further-work-command-line 1:11:05
[76]: @jblow-stream-2023-08-21-compiler-x9vuzatca5c 1:03:01
[77]: @jblow-stream-2019-01-29-happy-fun-compiler-bug-time 1:52:09
[78]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:36:38
[79]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:17
[80]: @valigo-2025-11-19-integrating-more-opengl-live-jai-programming 0:50:30
[81]: @jblow-stream-2019-01-29-compiler-debugging-simplification-4 0:27:20
[82]: @jblow-stream-2021-09-16-value 2:30:02
[83]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 0:04:43
[84]: @jblow-2018-02-05-super-stream-sunday-q-compiler-debugging 2:48:55
[85]: @reddit-2025-05-19-how-are-errors-idiomatically-predominantly-mt4j1co
[86]: @jblow-2018-05-29-compiler-livestream-overhauling-custom-link 0:25:15
[87]: @jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai 3:39:34
