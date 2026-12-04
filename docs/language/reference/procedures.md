# Procedures

Procedure declarations, parameters, return values, calls and procedure notes.

## Declarations and calls

A procedure definition uses the same declaration rule as a variable or constant, with `::` separating the name from its definition. [@valigo-2026-05-19-world-not-ready-jai, 0:03:55]

A call uses the procedure name followed by parentheses, as in `my_func()`. [@reddit-2026-11-11-sell-me-jai-19shfl0t9dx36]

A procedure call can resolve to a procedure, a macro, or a struct instantiation with arguments. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:27:34]

Procedure calls resolve among overloads with the same name that are in scope. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 2:17:07]

A regular overloaded call does not require type annotations. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 2:28:46]

Procedures can be passed as arguments to other procedures and assigned to variables. [@valigo-2026-05-19-world-not-ready-jai, 0:05:52]

A procedure may be declared inside another procedure and used only within it. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:33:06]

## Parameters

A procedure can accept default parameter values. [@valigo-2026-05-19-world-not-ready-jai, 0:25:02]

A procedure can take an array as an argument. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:44:51]

When a parameter has an enum type, a dot-prefixed argument such as `.A` can infer the enum value. [@reddit-2025-05-16-why-dont-jai-users-share-their-msn1uew]

Named arguments must match parameter names; a call with an unknown named argument is rejected. [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 2:33:39]

Named arguments can follow varargs arguments. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:20:48]

When a procedure call uses named arguments, the compiler sorts the arguments. [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 1:33:15]

When type checking a call to a varargs procedure, the compiler sorts arguments into their parameter positions and identifies those for the varargs list. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:24:14]

A varargs array includes a length that the compiler determines at compile time. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:24:27]

## Return values

A procedure declares its return type at the end of its declaration using `->`. [@reddit-2020-04-25-syntax-fokyb1v]

Procedure return types must be declared. [@reddit-2024-07-05-does-jai-support-return-type-inference-lbqw915]

A procedure can return multiple values. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:37:35]

A procedure can declare multiple return types separated by commas. [@reddit-2020-08-26-nonnull-pointers-g2wkok6]

A procedure can name its return variables and assign to those names. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:03:17]

A procedure with multiple return values requires all of them to be named to use a bare `return`. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:13:30]

A caller can use only the first return value of a procedure that returns multiple values. [@reddit-2023-02-10-transcript-december-2022-qa-j7ybd7v]

A multiple-value call cannot be used to expand arguments in another procedure call. [@reddit-2023-02-10-transcript-december-2022-qa-j7ybd7v]

Jai permits omitted return values when those return values have default values. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:46:23]

## Procedure types

A procedure type can specify named arguments and an explicit return type. [@jblow-2014-11-22-working-dependency-stuff, 0:01:42]

An empty return list can be omitted from a procedure type. [@reddit-2022-05-23-some-questions-about-jai-i9os9wj]

Procedure types include the types of all arguments and return values. [@jblow-stream-2020-06-22-programming-discussion-making-programming, 2:29:30]

## Procedure notes and modifiers

A flag set on a procedure declaration is the default at the call site unless overridden there. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party-angqmk0i3im, 2:55:02]

Procedure declaration notes attach only to declarations. [@jblow-2020-12-06-q-programming-language-beta-users, 1:36:42]

A procedure call can be marked for inlining by writing `inline` before the call. [@reddit-2026-07-17-can-i-inline-function-callsite-instead-oy3k3as]

A procedure declared with `#must` can be supplied as a function argument through a compile-time constant parameter. [@reddit-2022-08-20-some-new-questions-about-jai-il2z0dj]

## Lambdas

A lambda cannot capture a variable. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycska]

A lambda cannot currently be passed a following block as its body. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycska]

## Entry point

The `main` entry point takes no arguments and returns no values. [@valigo-2026-05-19-world-not-ready-jai, 0:04:17]

## Foreign procedures

A foreign declaration can bind a procedure to a library, as in the shown `foreign "user32"` declaration. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 3:44:06]

Using `foreign` disables context passing. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:31:41]

Foreign procedures cannot be polymorphic. [@jblow-stream-2019-01-29-compiler-programming-better-procedure-calls, 0:38:32]

Foreign procedures cannot return multiple values. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 1:14:02]
