# Errors and diagnostics

What the compiler reports as an error, how programs report errors, and the error-return idiom.

## Compile-time errors

A compile-time error stops compilation, and no executable is produced. An error reported without aborting compilation does not prevent the executable from being produced and run. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:36:23] [@valigo-2026-06-16-power-simplicity-jai, 0:29:30]

## Parse errors

Only the first parse error in each file is reported, and parsing of that file then stops. Parse errors are reported separately for each file. When a closing parenthesis is expected but different syntax appears, an error is reported. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 3:10:18] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 0:30:57] [@jblow-stream-2025-07-14-compiler-game-programming, 4:09:04]

## Error messages

An error is not always reported at the place where the mistake was made. After the error code, the message gives the file path, the line, and the column. For a unary or binary operator, the position is the operator itself, not the rightmost end of the expression. When a procedure type is printed in an error message, the compiler writes `#c_call`. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:05:25] [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 0:06:21] [@jblow-2015-03-10-q-arguments-return-values, 0:07:25] [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 1:09:25] [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 2:05:25]

## Silent checks

A silent check suppresses the error when type matching fails, and it tests whether a procedure matches an overload without instantiating it. While polymorphic overloads are matched, a failed match is not treated as a user error. Probing whether an operation is valid uses a silent type check, so a failed probe reports no error. When the compiler has to handle and report errors, it performs a type check that is not silent. [@jblow-stream-2023-08-21-compiler, 0:06:35] [@jblow-stream-2019-01-29-compiler-programming-polymorphism-cleanup, 1:29:08] [@jblow-stream-2019-01-29-compiler-debugging-simplification-2, 1:51:30] [@jblow-2015-04-24-auto-cast, 0:36:22] [@jblow-2015-04-24-auto-cast, 0:38:30]

## Undeclared identifiers and members

Using an identifier that has no declaration is an error, and so is using `color` where it is not in scope. If a name cannot be found, the message gives the closest match, chosen by approximate string comparison. An undeclared identifier does not always stop compilation at once. The compiler holds back the function that uses it, and if compilation becomes deadlocked with nothing left to compile, it reports the undeclared identifiers. [@jblow-stream-2023-07-12-treemap-viewer-part-3, 2:19:19] [@tsoding-daily-2021-08-19-2mpeg4yuv-part-2, 1:55:22] [@jblow-2018-09-25-game-engine-programming-particle-debugging, 1:07:18] [@jblow-2015-05-08-replacing-printf-part-3, 0:02:33] [@jblow-stream-2020-12-04-compiler-lets-make-this-cephes-math, 0:11:57]

The compiler detects use before declaration by comparing the position of an identifier in the file with the position of its declaration. Accessing a member that the named type does not define is a compile error. A bare identifier that is never declared is reported as an undeclared identifier error. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 0:42:37] [@jblow-2018-05-27-scope-speedup-part-1, 0:11:13] [@jblow-stream-2025-04-06-delivering-value-playtesters, 0:03:24] [@jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0, 1:21:29]

```jai
ship_v_shot_target_angle
```

## Type mismatches

Passing a value of the wrong type produces a type mismatch error at the place where the type is checked. In a comma-separated assignment, a mismatch identifies which argument caused the problem, and the offending variable's position in the list is given as an argument number. An expression that must be a struct and is not one is reported as an error. A type mismatch in a constructor call is reported without the construction site. [@jblow-stream-2022-01-28-getrect, 1:09:13] [@jblow-2015-03-10-arguments-return-values, 0:28:23] [@jblow-2015-03-10-arguments-return-values, 0:46:44] [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 3:05:13] [@jblow-stream-2019-01-29-sunday-night-error-message-improvement-stream, 0:46:13]

## Declarations

If the type position of a declaration holds an expression that is not a constant `Type`, the compiler reports that a constant `Type` is needed and states the type of the expression. The message notes that a missing `:` or `=` in a declaration is a common cause. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:11:37] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:13:26]

Omitting the semicolon after a declaration produces a message stating that a semicolon is expected after a declaration. The highlight for that error covers the declaration's last token when that position is available. [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 0:58:32] [@jblow-stream-2019-01-29-compiler-work-improving-recent-error-message, 0:58:46]

A redeclaration is reported with the location of the first declaration. An enum value that is too large for its type is reported with the value and the type's limit. [@data-types-variables-2026-11-20-learning-jai-programming-episode-3, 0:28:27] [@jblow-stream-2020-07-23-programming-compiler-bug-hunt, 0:24:06]

## Procedure calls

### Argument counts

A procedure call that omits a required argument is an error, and so is a call that supplies too many arguments. The too-many-arguments message can show the declaration that the argument name is bound to. Calling something that is not a procedure is also an error. [@jblow-stream-2021-03-29-consolation-prize, 0:26:13] [@jblow-stream-2021-11-12-compiler-fixprovements, 0:06:46] [@jblow-stream-2021-11-12-compiler-fixprovements, 0:18:06] [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 0:56:33]

### Overload resolution

Overloads are matched in silent mode, and an error is reported only when no overload matches. An invalid candidate is rejected, and if no overload works, the procedure-call checks run again with error reporting enabled to explain why the calls failed. A call to an overloaded procedure with wrong arguments produces an overload resolution message. [@jblow-stream-2023-01-30-compiler-situation, 0:45:44] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 0:18:15] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 0:18:23] [@jblow-clips-2024-10-13-jonathan-blow-function-naming, 0:04:13] [@jblow-stream-2022-03-13-ui-situation, 0:21:54]

The overload resolution message gives the locations of all candidates. When an overload failure is reported, the definition site is used as the location, so the actual overload is shown. The message lists the possible overloads without their input types. Each overload records which import brought it into a namespace, so an error can explain why several overloads are present. [@jblow-clips-2024-10-13-jonathan-blow-function-naming, 0:04:43] [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard-uywec9la0, 1:21:39] [@jblow-stream-2024-10-05-vrholio, 0:19:52] [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 0:42:16] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 0:24:18]

## Polymorphic procedures and structs

When a compile error is reported at the end of a chain of function polymorphs, the error output includes the polymorph parameters. While polymorph solving reports an error, the compiler searches upward for a polymorph being solved and uses it to supply the calling-site information. An error for an unresolved polymorphic procedure is deferred until polymorphing fails, so that earlier binding steps can succeed. Constructing a polymorphic struct without supplying its required arguments is an error. The compiler does not currently report the stack of compile-time polymorphs involved in an error. [@jblow-stream-2023-03-30-highlight-programming-language-q, 1:02:24] [@jblow-stream-2023-08-21-compiler-x9vuzatca5c, 1:03:01] [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 1:52:09] [@jblow-stream-2021-11-01-compilers-can-compile-programs, 0:32:51] [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 1:11:05]

## Macros and metaprograms

Macros are expanded later in compilation, so an error that depends on expansion cannot occur during parsing. A syntax error in code passed to a macro is reported at the place where the syntax was expected, whereas an undeclared identifier can appear only after expansion. An undeclared identifier that comes from a macro is reported with the file and line of the macro call, but the report does not say which macro-use scope the identifier was expected to come from. A compile-time assertion failure can be reported with a note that it occurred while an unnamed macro was being expanded. [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:36:11] [@jblow-2019-08-18-compiler-q-macros-iteration, 0:36:06] [@jblow-stream-2025-02-26-delivering-value-people, 2:39:14] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:07:50] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 1:12:30]

User-written metaprograms can check at compile time, including the arguments passed to print procedures, and they can check for errors beyond those the compiler performs on its own. A metaprogram cannot handle a type-check error by inserting code that makes compilation succeed. A compile-time error raised by a metaprogram points to the source line and column of the call site. A crash during compile-time execution is reported as possibly a fault in the user's program rather than in the compiler. [@jblow-stream-2021-04-16-default-metaparty, 0:31:17] [@jblow-2017-08-04-slideshow-program, 0:12:46] [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:10:19] [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:19:27] [@jblow-stream-2021-09-16-value, 2:30:02]

## Runtime errors

At run time, a program can stop executing with a runtime error when it reaches an abnormal condition, such as an out-of-bounds index into an array or string. Division by a literal zero is a compile-time error. Dividing by a variable whose value is zero causes a run-time panic, which is reported with a stack trace. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:36:38] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:17]

## Warnings

Compilation continues after a warning is issued. The compiler has no general warnings built in, but a library using metaprogramming can implement warnings. The compiler warns when not all control paths in a procedure return a value. [@writing-my-first-2026-11-18-learning-jai-programming-episode-1, 1:36:28] [@jblow-stream-2019-01-29-compiler-work-yp3me4lzeik, 0:54:38] [@jblow-stream-2019-01-29-compiler-debugging-simplification-programming, 1:54:45]

A struct that generates a large volume of Type_Info data produces a warning that gives the size in bytes. The warning suggests `#type_info none` for removing almost all of that data when member type information is not needed. [@jblow-stream-2021-08-26-juicing-2, 1:15:44] [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-yhlocm7h0ny, 1:21:04]

## Compiler failures

The compiler can produce an internal compiler error that has no proper message. It also uses an internal compiler error as a safeguard for a case that might be legitimate. [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:50:30] [@jblow-stream-2019-01-29-compiler-debugging-simplification-4, 0:27:20]

## Link and workspace errors

A link error is reported when a referenced function has not been defined. If a dynamic library fails to load, the error gives the full chain of imports that led to the failure. [@jblow-2018-05-29-compiler-livestream-overhauling-custom-link, 0:25:15] [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:39:34]

The compiler can report that a workspace contains errors without listing them. A workspace error does not always produce a nonzero exit code. [@jblow-stream-2021-10-02-line-must-be-drawn-here-jean, 2:27:10] [@jblow-stream-2019-01-29-late-night-compiler-fixin, 0:12:15]

## Reporting errors from code

`compiler report error` attaches a file name, a line number, and a character number to the error text. Using it causes the compiler to terminate. `compiler_report` can abort compilation when a linter finds violations. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks-bhgbcjiaq8, 1:22:36] [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 0:50:40] [@valigo-2026-06-16-power-simplicity-jai, 0:32:00]

## Error values

Errors in Jai are represented by values. Procedures report errors through their return values, and exception handling is not used for this. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:04:43] [@jblow-2018-02-05-super-stream-sunday-q-compiler-debugging, 2:48:55]
