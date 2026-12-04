# Procedures

Procedure declarations, parameters, return values, calls and procedure notes.

## Declarations and calls

A procedure definition uses the same declaration rule as a variable or constant, with `::` separating the name from its definition. [@community-videos-4, 0:03:55]

A call uses the procedure name followed by parentheses, as in `my_func()`. [@reddit-2]

A procedure call can resolve to a procedure, a macro, or a struct instantiation with arguments. [@stream-archives-23, 1:27:34]

Procedure calls resolve among overloads with the same name that are in scope. [@stream-archives-23, 2:17:07]

A regular overloaded call does not require type annotations. [@stream-archives-23, 2:28:46]

Procedures can be passed as arguments to other procedures and assigned to variables. [@community-videos-4, 0:05:52]

A procedure may be declared inside another procedure and used only within it. [@stream-archives-77, 2:33:06]

## Parameters

A procedure can accept default parameter values. [@community-videos-4, 0:25:02]

A procedure can take an array as an argument. [@jblow-streams-8, 1:44:51]

When a parameter has an enum type, a dot-prefixed argument such as `.A` can infer the enum value. [@reddit-65]

Named arguments must match parameter names; a call with an unknown named argument is rejected. [@community-videos-2, 2:33:39]

Named arguments can follow varargs arguments. [@stream-archives-64, 1:20:48]

When a procedure call uses named arguments, the compiler sorts the arguments. [@stream-archives-23, 1:33:15]

When type checking a call to a varargs procedure, the compiler sorts arguments into their parameter positions and identifies those for the varargs list. [@stream-archives-64, 1:24:14]

A varargs array includes a length that the compiler determines at compile time. [@stream-archives-64, 1:24:27]

## Return values

A procedure declares its return type at the end of its declaration using `->`. [@reddit-6]

Procedure return types must be declared. [@reddit-57]

A procedure can return multiple values. [@community-videos-10, 2:37:35]

A procedure can declare multiple return types separated by commas. [@reddit-11]

A procedure can name its return variables and assign to those names. [@community-videos-7, 0:03:17]

A procedure with multiple return values requires all of them to be named to use a bare `return`. [@community-videos-7, 0:13:30]

A caller can use only the first return value of a procedure that returns multiple values. [@reddit-29]

A multiple-value call cannot be used to expand arguments in another procedure call. [@reddit-29]

Jai permits omitted return values when those return values have default values. [@jblow-streams-8, 1:46:23]

## Procedure types

A procedure type can specify named arguments and an explicit return type. [@jblow-streams-12, 0:01:42]

An empty return list can be omitted from a procedure type. [@reddit-19]

Procedure types include the types of all arguments and return values. [@stream-archives-77, 2:29:30]

## Procedure notes and modifiers

A flag set on a procedure declaration is the default at the call site unless overridden there. [@stream-archives-61, 2:55:02]

Procedure declaration notes attach only to declarations. [@jblow-talks-4, 1:36:42]

A procedure call can be marked for inlining by writing `inline` before the call. [@reddit-100]

A procedure declared with `#must` can be supplied as a function argument through a compile-time constant parameter. [@reddit-21]

## Lambdas

A lambda cannot capture a variable. [@reddit-35]

A lambda cannot currently be passed a following block as its body. [@reddit-35]

## Entry point

The `main` entry point takes no arguments and returns no values. [@community-videos-4, 0:04:17]

## Foreign procedures

A foreign declaration can bind a procedure to a library, as in the shown `foreign "user32"` declaration. [@community-videos-6, 3:44:06]

Using `foreign` disables context passing. [@stream-archives-78, 0:31:41]

Foreign procedures cannot be polymorphic. [@stream-archives-87, 0:38:32]

Foreign procedures cannot return multiple values. [@jblow-streams-3, 1:14:02]
