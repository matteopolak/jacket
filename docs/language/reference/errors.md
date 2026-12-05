# Errors and diagnostics

What the compiler reports as an error, how programs report errors, and the error-return idiom.

## Compile-time errors

Compilation halts on a compile-time error, and the compiler emits no executable. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:36:23]

Accessing a member that the named type does not define is a compile-time error. [@jblow-stream-2025-04-06-delivering-value-playtesters, 0:03:24]

## Diagnostic output

An error message shows the file path, the line and the column, placed after the error code. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:06:21]

An error can name a position other than the spot where the author went wrong. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:05:25]

In the log, error lines are colored red, whereas the file output begins them with an `error:` prefix. [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 0:19:45]

An error report may carry related context beside the message. [@jblow-2015-03-10-q-arguments-return-values, 0:07:25]

`show error context` prints chosen lines of a source file, similar to the context shown with an error. [@jblow-2018-05-31-livestream-improving-code-positions-reported-r5mrstizva8, 2:10:14]

If an error report has long runs of blank space, the compiler tries to leave out the surrounding context, and the line it names can be wrong. [@jblow-2018-07-26-game-engine-programming-sound-hud, 0:39:30]

The compiler highlights error regions that span many lines. [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:57:19]

For a unary or binary operator, the error position is the operator token, not the rightmost extent of the expression. [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 1:09:25]

The source location of an error is copied onto the syntax node it concerns. [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time-29bsbcpboje, 0:28:31]

When a workspace exists, procedure error messages include the workspace name alongside its number. [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 4:24:24]

A workspace may report errors without listing what they are. [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 2:27:10]

A workspace that reports errors does not always end with an error exit code. [@jblow-stream-2019-01-29-late-night-compiler-fixin, 0:12:15]

## Syntax and parse errors

When a closing parenthesis is expected but other syntax appears, the compiler reports a syntax error. [@jblow-stream-2025-07-14-compiler-game-programming, 4:09:04]

Parsing of a file stops after its first parse error. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 3:10:18]

Parse errors can be reported separately for each file. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 0:30:57]

A declaration without a semicolon is reported with a message beginning `Semicolon expected`. [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 0:58:32]

When the position is known, the highlighted range for the missing semicolon ends at the declaration's last token. [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 0:58:46]

## Declarations and types

A declaration whose type slot holds an expression instead of a constant Type is reported as needing a constant Type, and the report names the expression's type. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:11:37]

The report for a type slot names a missing `:` or `=` as a common cause. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:13:26]

Passing a value of an incorrect type is a type mismatch, reported at the place where its type is validated. [@jblow-stream-2022-01-28-getrect, 1:09:13]

For a type mismatch in a constructor call, the construction site is omitted from the report. [@jblow-stream-2019-01-29-sunday-night-error-message-improvement-stream, 0:46:13]

An expression that must be a struct but is not one is an error. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 3:05:13]

An enum value too large for its type is an error, and the message gives the value and the type's limit. [@jblow-stream-2020-07-23-programming-compiler-bug-hunt, 0:24:06]

## Undeclared identifiers

Using an identifier that has no visible declaration is an error. [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:19:19] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:11:57] [@tsoding-daily-2021-08-19-2mpeg4yuv-part-2, 1:55:22]

An undeclared identifier makes the compiler defer compiling the function that contains it, and if no further compilation is possible, the compiler reports the undeclared identifiers. [@jblow-2015-05-08-replacing-printf-part-3, 0:02:33]

Within a struct body, an undeclared name may go unreported. [@jblow-stream-2019-01-29-night-time-compiler-crash-fixes, 0:40:14]

A placeholder left unfilled at file scope triggers a search for near-miss declarations, which are listed in the report. [@jblow-stream-2023-07-21-quality-craftsmanship, 2:33:43]

Use of an identifier before its declaration is detected by comparing the two positions in the file. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 0:42:37]

A redeclaration is an error; the report points at the earlier declaration. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:28:27]

## Silent checks

A silent check suppresses the error that a failed type match would otherwise produce, and matching of polymorphic overloads runs in silent mode. [@jblow-stream-2023-08-21-compiler, 0:06:35] [@jblow-stream-2019-01-29-compiler-debugging-simplification-2, 1:51:30]

A silent check can decide if a procedure fits an overload, without attempting to instantiate it. [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 1:29:08]

A probe that checks whether an operation is allowed runs silently, so a failed probe produces no error. [@jblow-2015-04-24-auto-cast, 0:36:22]

Non-silent type checks are used when the compiler must handle and report errors. [@jblow-2015-04-24-auto-cast, 0:38:30]

## Procedure calls and overloads

Leaving out a required argument in a procedure call is an error. [@jblow-stream-2021-03-29-consolation-prize, 0:26:13]

When the omitted argument is `size`, the compiler reports that its value is missing. [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 3:09:09]

A call that supplies too many arguments is an error. [@jblow-stream-2021-11-12-compiler-fixprovements, 0:06:46]

The message for too many arguments may name the declaration that an extra argument is bound to. [@jblow-stream-2021-11-12-compiler-fixprovements, 0:18:06]

Calling a value that is not a procedure is an error. [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 0:56:33]

Overloads are tried in silent mode, so an error is reported only when no candidate matches. [@jblow-stream-2023-01-30-compiler-situation, 0:45:44]

When a candidate overload does not fit, the check returns false for it. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-lnwkzb7vbk, 0:18:15]

If no overload fits, error reporting is turned on, the call check runs again to explain the failures, and the result is a procedure call mismatch report. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 0:18:23] [@jblow-stream-2022-03-13-ui-situation-aw6p0qyyze0, 0:21:54]

A procedure call error lists the candidate overloads without their input types. [@jblow-stream-2024-10-05-vrholio, 0:19:52] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 0:24:18]

An overload failure is attributed to the overload's definition site, so the message shows the overload that failed. [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 1:21:39]

Each overload entry records which import brought it into a namespace, so an error can explain why several overloads are present. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 0:42:16]

Redundant overload error messages are not printed twice. [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 2:49:00]

The compiler writes `#c_call` when it prints a procedure type in an error. [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25]

A procedure name can be missing from an error when that procedure has no identifier of its own. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 3:36:41]

## Polymorphic procedures

Omitting the required arguments of a polymorphic struct at construction is an error. [@jblow-stream-2021-11-01-compilers-can-compile-programs, 0:32:51]

At the end of a chain of function polymorphs, the error output includes their parameters. [@jblow-stream-2023-03-30-highlight-programming-language-q, 1:02:24]

The compiler does not report the chain of compile-time polymorphs that led to an error. [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 1:11:05]

When an error arises during polymorph solving, the compiler searches outward for the polymorph in progress and takes calling-site information from it. [@jblow-stream-2023-08-21-compiler-x9vuzatca5c, 1:03:01]

The compiler postpones reporting an unresolved polymorphic procedure until polymorphing fails, which lets earlier binding steps succeed. [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 1:52:09]

## Metaprograms

User-written metaprograms can perform compile-time checks that go beyond the checks the compiler performs itself. [@jblow-2017-08-04-slideshow-program, 0:12:46] [@jblow-stream-2021-04-16-default-metaparty, 0:31:17]

A compile-time error raised by a metaprogram is attributed to the call site, with a line and a column. [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:19:27]

A metaprogram cannot handle a type-check error by inserting code that repairs the compilation. [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:10:19]

Invoking `compiler report error` terminates the compiler. [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 0:50:40]

A report produced by `compiler report error` gives a file name, a line number, a character position and the error text. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 1:22:36]

A linter violation can make `compiler_report` abort the build. [@valigo-2026-06-16-power-simplicity-jai, 0:32:00]

Compile-time import handling can supply a package that an import needs but cannot find. [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:09:31]

## Macros

Macro expansion takes place later in compilation, so errors that depend on expansion cannot occur during parsing. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:36:11]

For a syntax error in code given to a macro, the report points to the spot where a syntax element was expected. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:36:06]

An undeclared identifier can arise after expansion. [@jblow-2019-08-18-compiler-q-macros-iteration, 0:36:06]

For an undeclared name coming from a macro, the report gives the file and line of the macro invocation. [@jblow-stream-2025-02-26-delivering-value-people, 2:39:14]

For macro expansions, the report leaves open the macro-use scope that an undeclared name should come from. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:07:50]

The compiler can attach a note to a failed compile-time assertion inside an unnamed macro, saying the failure came during expansion. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:12:30]

## Warnings

The compiler has no general built-in warnings; warnings are usually provided by libraries that use metaprogramming, with some exceptions. [@jblow-2018-05-31-livestream-improving-code-positions-reported-r5mrstizva8, 0:48:02] [@jblow-stream-2019-01-29-compiler-work-yp3me4lzeik, 0:54:38]

The compiler can issue a warning for a control path inside a procedure that returns no value. [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:54:45]

Warnings leave compilation running. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:36:28]

The compiler aims to keep warnings few, treating each issue as either an error or a non-error. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 1:19:00]

For a struct whose generated `Type_Info` data is large, the compiler issues a warning that gives the size in bytes. [@jblow-stream-2021-08-26-juicing-2, 1:15:44]

The warning reports the size of debug information and type metadata attached to the struct, not the struct's own footprint. [@jblow-2019-04-05-compiler-programming-intrinsic-compare-swap, 2:11:27]

## Runtime errors

At runtime, indexing past the end of an array or string stops the program with a runtime error. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:36:38]

Dividing by a literal zero is rejected at compile time, whereas dividing by a zero held in a variable halts the program with a runtime panic and a stack trace. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:17]

## Internal and link errors

An internal compiler error may appear with no informative diagnostic attached. [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:50:30]

When the compiler meets something it cannot handle yet, it falls back to an internal compiler error. [@jblow-2017-12-20-compiler-debugging-simplification-nov-27-c, 0:26:32]

A referenced function with no definition causes the compiler to report a link error. [@jblow-2018-05-29-compiler-livestream-overhauling-custom-link, 0:25:15]

A failed dynamic library load produces a report that names each import in the chain leading to it. [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:39:34]

## Error values and returns

In Jai, errors are represented as values, and procedures report errors by returning them rather than through exception handling. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:04:43] [@jblow-2018-02-05-super-stream-sunday-q-compiler-debugging, 2:48:55]

A procedure can return an enum value rather than a bool, so that error kinds are distinguished. [@reddit-2025-05-19-how-are-errors-idiomatically-predominantly-mt4j1co]

A struct value may be returned to carry further detail about a failure. [@reddit-2025-05-19-how-are-errors-idiomatically-predominantly-mt4j1co]
