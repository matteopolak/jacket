# Errors and diagnostics

What the compiler reports as an error, how programs report errors, and the error-return idiom.

## Compile-time errors and warnings

A compile-time error stops compilation, and no executable is produced. A warning does not stop compilation. The compiler has no general built-in warnings, so most warnings are supplied by libraries that use metaprogramming, with a few exceptions.[1][2][3][4]

The compiler can warn when some control path through a procedure does not return a value. It also warns when a struct generates a large amount of `Type_Info` data, and that warning reports the generated size in bytes. The size measures the debug information and runtime type information for the struct, not the struct itself. The warning suggests `#type_info none`, which removes almost all of that data when member type information is not needed.[5][6][7][8][9]

## Error messages

The error code is followed by the file path, the line, and the column. The reported position is not always the place where the mistake was made. In the log output, errors are shown in red, whereas the file output begins each error with the prefix `error:`.[10][11][12]

An error report can be accompanied by related context. `show error context` prints selected lines of a file, in the same form the compiler uses for its automatic context of an error. The compiler tries to omit context that contains many blank lines, and in doing so it can name the wrong line. A procedure type printed in an error message appears as `#c_call`.[13][14][15][16]

Because the compiler knows what a feature built into it does, its messages about that feature can be more precise. An error about a struct can refer to the struct declaration itself.[17][18]

## Error ranges

For a unary or binary operator, the parser places the error position on the operator token, not on the rightmost part of the expression. An operator expression may have only its operator underlined, whereas a procedure call or declaration is meant to be underlined across its whole construct. When an identifier is built with incorrect location data, the caret can land at the wrong place.[19][20][21]

## Workspace errors

A workspace can be reported as containing errors while the errors themselves are not listed. The compiler does not always exit with an error exit code when a workspace reports an error. When a workspace exists, a compiler message about a procedure includes the workspace name as well as the number.[22][23][24]

## Errors reported from code

`compiler report error` terminates compilation. The error it reports consists of a file name, a line number, a character number, and an error string.[25][26]

Metaprograms can perform error checks beyond those the compiler performs on its own. A compile-time error raised by a metaprogram points to the source line and column of the call site. A metaprogram cannot resolve a type-check error by inserting code that lets compilation succeed. `compiler_report` can abort compilation when a linter finds violations.[27][28][29][30][31]

## Undeclared identifiers

An identifier used without a declaration in scope is a compile-time error, and an undeclared identifier on its own is rejected with an error. The example below consists of one such identifier, with no declaration for it, and it shows that the compiler reports the bare name as an error.[32][33][34][35][36][37]

```jai
ship_v_shot_target_angle
```

A name that cannot be found as a variable triggers a fuzzy string match, and the closest name is shown in the message. For a file-scope placeholder that has no value, the compiler looks for near-miss declarations that would have filled it and includes them in the report.[38][39]

An undeclared identifier postpones compilation of the function that contains it. When no further progress is possible, the compiler reports the undeclared identifiers. Inside a struct body, an undeclared name can go unreported, because being inside the struct suppresses that diagnostic. An undeclared name that shares a scope with a compound declaration can produce a misleading message.[40][41][42]

## Declaration order

The compiler detects a use that precedes its declaration by comparing the positions of the two in the file. Declaring a name that already exists is a redeclaration error, and the error indicates where the first declaration is.[43][44]

## Parse and syntax errors

Parse errors are reported for each file separately. Within a file, only the first parse error is reported, and the compiler then stops parsing that file.[45][46][47]

A missing closing parenthesis is reported when the parser finds different syntax where it expects that parenthesis. A declaration without a semicolon is reported as a missing semicolon; jaic words it as ``expected `;` after statement``. When the position is known, the highlighted range ends at the declaration's last token.[48][49][50]

When an expression occupies the type position of a declaration where a constant `Type` is required, the compiler reports that a constant `Type` is needed and states the type of the expression. A missing colon or equals sign in a declaration commonly causes this error.[51][52]

## Macro expansion errors

Macro expansion happens after parsing, so an error that depends on expansion is not raised during parsing. A syntax error in code given to a macro is reported at the position where the parser expected that syntax. An undeclared identifier, by contrast, can only appear once expansion has taken place.[53][54]

An undeclared identifier that originates in a macro is reported with the file and line of the macro call. The report does not say which macro-use scope the identifier was expected to come from. A failed compile-time assertion can be reported as having occurred while an unnamed macro was being expanded.[55][56][57]

## Procedure call arguments

A procedure call that omits a required argument is an error. The message reports that a value for the omitted argument is missing. A call that supplies more arguments than the procedure declares is an error. The message can display the declaration that the argument name refers to.[58][59][60][61]

## Type errors

Type mistakes are reported at compile time. Some type-error reports are not implemented, and the compiler may print a request that such a report be implemented.[62][63]

An argument of the wrong type produces a type mismatch error at the point where the type is checked. In a comma-separated assignment, a type mismatch is reported against the argument that caused it, and the error gives that argument's position in the list as an argument number.[64][65][66]

A value that must be a struct but is not one is an error. Accessing a member that the named type does not define is an error, and so is calling a value that is not a procedure. An enum value too big for its type produces a message that states the value and the limit.[67][68][69][70]

Constructing a polymorphic struct without its required arguments is an error, although the message may be unclear. When a constructor call has a type mismatch, the construction site is left out of the report. Type mismatches inside a struct literal are reported with improved messages.[71][72][73]

## Silent checks

A silent check suppresses the error that a failed type match would otherwise raise. A probe that determines whether an operation is valid runs silently, so a failed probe reports nothing. A silent check can also test whether a procedure is a matching overload, without instantiating it.[74][75][76]

Overload matching on polymorphic procedures runs in silent mode, so a mismatch there is not reported to the user as an error. Where the compiler must handle and report an error, it uses a non-silent type check.[77][78]

## Overload resolution

Procedure-call overloads are tried in silent mode, and a mismatch is reported only when every candidate fails. An invalid candidate yields `false` during matching. When no overload works, procedure-call checking runs again with error reporting enabled, which explains why the calls failed.[79][80][81][82]

Calling an overloaded procedure with bad arguments produces an overload resolution message, and a procedure-call error can list the candidate overloads. That message does not show the input types of the candidates. For overload failures, the location shown is the definition site, so the actual overload appears. The message gives the location of every candidate match, which is intended behaviour.[83][84][85][86][87]

Each overload entry records which import brought it into a namespace, so an error can explain why several overloads are present. A procedure name may be missing from the message when the procedure expression has no identifier.[88][89]

Redundant messages about overloaded procedures are not printed twice. For overloaded procedures with identical argument lists that are linked by hand through constant expressions, the messages contain extra information.[90][91]

## Polymorphic procedure errors

When an error arises at the end of a chain of function polymorphs, the output includes the polymorph parameters. The compiler does not currently report the chain of compile-time polymorphs that led to the error.[92][93]

An error raised while a polymorph is being solved makes the compiler search upward for the polymorph under solution, and that polymorph supplies the calling-site information. An error for an unresolved polymorphic procedure is delayed until polymorphing fails, so earlier binding steps can still succeed.[94][95]

## Runtime errors

At runtime, an abnormal condition, such as an out-of-bounds array or string index or a division by zero, may stop the program with a runtime error. A divisor written as a literal zero is a compile-time error. A divisor held in a variable that is zero produces a runtime panic, which carries a stack trace.[96][97]

## Internal compiler errors

The compiler can emit an internal compiler error that has no proper error message. For an input that may be legitimate, the compiler can fall back on an internal compiler error as a safety valve. If a crash occurs during compile-time execution, the compiler reports that the fault may lie in the user-level program rather than in the compiler.[98][99][100]

## Error values

Errors are represented as values, and procedures report them by returning values rather than by exception handling. A struct can be returned to include further details about an error.[101][102][103]

## Link errors

A reference to a function that has no definition produces a link error. If a dynamic library fails to load, the report lists the full chain of imports that led to the failure.[104][105]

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
[14]: @jblow-2018-05-31-livestream-improving-code-positions-reported 2:10:14
[15]: @jblow-2018-07-26-game-engine-programming-sound-hud 0:39:30
[16]: @jblow-stream-2021-07-30-harvey-dent-can-we-trust-him 2:05:25
[17]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 1:50:12
[18]: @jblow-2017-06-27-polymorphism-cleanup-5 0:52:02
[19]: @jblow-stream-2019-01-29-compiler-work-improving-recent-error-message 1:09:25
[20]: @jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location 0:43:13
[21]: @jblow-stream-2019-01-29-morning-compiler-work-syntax-tree-location 0:33:24
[22]: @jblow-stream-2021-10-02-line-must-be-drawn-here-jean 2:27:10
[23]: @jblow-stream-2019-01-29-late-night-compiler-fixin 0:12:15
[24]: @jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer 4:24:24
[25]: @jblow-stream-2020-06-22-metaprogramming-further-work-command-line 0:50:40
[26]: @jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8 1:22:36
[27]: @jblow-2017-08-04-slideshow-program 0:12:46
[28]: @jblow-stream-2021-04-16-default-metaparty 0:31:17
[29]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:19:27
[30]: @wookash-podcast-2026-04-22-valigos-cursed-jai-macros 0:10:19
[31]: @valigo-2026-06-16-power-simplicity-jai 0:32:00
[32]: @jblow-stream-2023-07-12-treemap-viewer-part-3 2:19:19
[33]: @tsoding-daily-2021-08-19-2mpeg4yuv-part-2 1:55:22
[34]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid 1:15:39
[35]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:20:00
[36]: @jblow-stream-2021-03-29-consolation-prize 0:51:17
[37]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 1:21:29
[38]: @jblow-2018-09-25-game-engine-programming-particle-debugging 1:07:18
[39]: @jblow-stream-2023-07-21-quality-craftsmanship 2:33:43
[40]: @jblow-2015-05-08-replacing-printf-part-3 0:02:33
[41]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 0:40:14
[42]: @jblow-stream-2023-07-07-late-night-compiler-powered-by-eggs 0:50:20
[43]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 0:42:37
[44]: @data-types-variables-2026-11-20-learning-jai-programming-episode-3 0:28:27
[45]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:30:57
[46]: @jblow-stream-2020-06-22-programming-discussion-making-programming 3:10:18
[47]: @jblow-2020-12-06-q-programming-language-users 2:37:00
[48]: @jblow-stream-2025-07-14-compiler-game-programming 4:09:04
[49]: @jblow-stream-2019-01-29-compiler-work-improving-recent-error-message 0:58:32
[50]: @jblow-stream-2019-01-29-compiler-work-improving-recent-error-message 0:58:46
[51]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:11:37
[52]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:13:26
[53]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 0:36:11
[54]: @jblow-2019-08-18-compiler-q-macros-iteration 0:36:06
[55]: @jblow-stream-2025-02-26-delivering-value-people 2:39:14
[56]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 0:07:50
[57]: @jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go 1:12:30
[58]: @jblow-stream-2021-03-29-consolation-prize 0:26:13
[59]: @jblow-stream-2020-01-07-metaprogramming-stuff-2 3:09:09
[60]: @jblow-stream-2021-11-12-compiler-fixprovements 0:06:46
[61]: @jblow-stream-2021-11-12-compiler-fixprovements 0:18:06
[62]: @tsoding-daily-2025-09-01-no-gpu-graphics-near-clipping-plane 1:33:19
[63]: @tsoding-daily-2021-12-18-we-need-faster-assembler 0:01:37
[64]: @jblow-stream-2022-01-28-getrect 1:09:13
[65]: @jblow-2015-03-10-arguments-return-values 0:28:23
[66]: @jblow-2015-03-10-arguments-return-values 0:46:44
[67]: @jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery 3:05:13
[68]: @jblow-stream-2025-04-06-delivering-value-playtesters 0:03:24
[69]: @jblow-stream-2021-08-02-harvey-dent-can-we-trust-him 0:56:33
[70]: @jblow-stream-2020-07-23-programming-compiler-bug-hunt 0:24:06
[71]: @jblow-stream-2021-11-01-compilers-can-compile-programs 0:32:51
[72]: @jblow-stream-2019-01-29-sunday-night-error-message-improvement-stream 0:46:13
[73]: @jblow-stream-2023-08-21-compiler-x9vuzatca5c 1:01:13
[74]: @jblow-stream-2023-08-21-compiler 0:06:35
[75]: @jblow-2015-04-24-auto-cast 0:36:22
[76]: @jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup 1:29:08
[77]: @jblow-stream-2019-01-29-compiler-debugging-simplification-2 1:51:30
[78]: @jblow-2015-04-24-auto-cast 0:38:30
[79]: @jblow-stream-2023-01-30-compiler-situation 0:45:44
[80]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard 0:18:15
[81]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0 0:18:23
[82]: @jblow-stream-2022-03-13-ui-situation 0:21:54
[83]: @jblow-clips-2024-10-13-jonathan-blow-function-naming 0:04:13
[84]: @jblow-stream-2019-01-29-compiler-work-using-improvements 0:24:18
[85]: @jblow-stream-2024-10-05-vrholio 0:19:52
[86]: @jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0 1:21:39
[87]: @jblow-clips-2024-10-13-jonathan-blow-function-naming 0:04:43
[88]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 0:42:16
[89]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 3:36:41
[90]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 2:49:00
[91]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 2:39:16
[92]: @jblow-stream-2023-03-30-highlight-programming-language-q 1:02:24
[93]: @jblow-stream-2020-06-22-metaprogramming-further-work-command-line 1:11:05
[94]: @jblow-stream-2023-08-21-compiler-x9vuzatca5c 1:03:01
[95]: @jblow-stream-2019-01-29-happy-fun-compiler-bug-time 1:52:09
[96]: @writing-my-first-2026-11-18-learning-jai-programming-episode-1 1:36:38
[97]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 0:29:17
[98]: @valigo-2025-11-19-integrating-more-opengl-live-jai-programming 0:50:30
[99]: @jblow-stream-2019-01-29-compiler-debugging-simplification-4 0:27:20
[100]: @jblow-stream-2021-09-16-value 2:30:02
[101]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 0:04:43
[102]: @jblow-2018-02-05-super-stream-sunday-q-compiler-debugging 2:48:55
[103]: @reddit-2025-05-19-how-are-errors-idiomatically-predominantly-mt4j1co
[104]: @jblow-2018-05-29-compiler-livestream-overhauling-custom-link 0:25:15
[105]: @jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai 3:39:34
