# Scopes and identifiers

Scopes, file and global scope, identifier lookup, shadowing and export.

## Identifiers

Whitespace does not affect identifiers. An identifier can name a struct's internal member without dereferencing the struct. A unary `.` identifier resolves to an enum value when the surrounding context fixes the enum type. [@valigo-2025-01-17-releasing-else-return-macros-today, 4:08:26] [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 0:46:41] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:26:11]

## Constant identifiers

A constant identifier is also valid in other constant contexts. When a comma-separated assignment has one value on its right-hand side, that value may be a constant identifier, even if the identifier reaches a literal through other identifiers. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:10:50] [@jblow-2017-12-20-compiler-debugging-simplification-nov-27, 0:21:58]

## Blocks and scopes

A block may exist without having a scope of its own. A scope opened with curly braces inside a procedure has no name. A variable declared inside an explicit scope does not leak into the surrounding scope. An empty brace-delimited scope is written as follows. [@jblow-stream-2023-10-22-delivering-value-people, 0:36:11] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 2:17:17] [@tsoding-daily-2021-05-14-particle-simulation-opengl-offline-stream-04, 3:26:53]

```jai
{ }
```

## Imperative scopes

Statements in an imperative scope are read from top to bottom and run in that order. A procedure used by a statement must be defined earlier in the same scope. Because types cannot be forward declared, not every type and procedure can be placed in an imperative scope. An item that appears earlier in an imperative scope generally has to be inferred before an item that depends on it. The compiler processes an imperative scope in order, because a `#run` directive or an `if` condition placed later can rely on a constant that appears before it. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:18:35] [@jblow-stream-2019-01-29-compiler-improvement-stream, 0:17:32] [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:19:52] [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 4:11:35] [@jblow-stream-2023-07-20-compiler-situation, 1:24:17]

## Declarative and data scopes

The top level and the body of a struct are declarative scopes, and their statements have no relative order. A procedure placed in a declarative scope need not be defined ahead of the statements that call it. A data scope contains declarations and executes no code at runtime, so its declarations have no ordering among themselves. Statement order matters in an imperative scope but not in a data scope. [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:28:09] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:22:37] [@jblow-stream-2019-01-29-compiler-improvement-stream, 0:18:25] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:22:51] [@jblow-stream-2019-01-29-night-time-compiler-improvement-stream, 2:51:18]

Runtime statements are rejected in a data scope, because no well-defined time exists to execute them. An imperative statement placed in a data scope is rejected during type inference, and a procedure call cannot stand alone as a statement there. Iterators cannot be inserted into a data scope. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:21:12] [@jblow-stream-2020-12-04-programming-compiler-improvementing, 1:39:31] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:41:14] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:45:10]

A data scope can open inside an imperative scope, usually through an enum or struct declaration. A procedure defined later in a data scope can still be called. A `#run` directive placed in a data scope is queued on its own. [@jblow-2018-05-29-scope-speedup-part-2, 0:42:18] [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 0:37:04] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:34:32]

## Global scope

Declarations at global scope across files have no fixed order, and the compiler resolves references across files in as many passes as needed. A declaration at global scope does not produce a stack variable. A procedure with a null parent is not placed in any program scope. [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:18:32] [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 3:20:38] [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:19:00]

Sub-blocks are not legal at global scope. A declaration followed by a bare assignment to that variable is not accepted at global scope at present. [@jblow-stream-2019-01-29-night-time-compiler-crash-fixes, 0:40:39] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:22:40]

```jai
a_thing: u8;
a_thing = 5;
```

## File scope

Each source file provides one file scope, and folders have no equivalent. Identifiers that are not explicitly exported remain in that file scope. Declarations in file scope cannot be seen from other files unless they are exported with `#scope export`. Code that follows `Scope file` is private to its file, and `import` or `load` does not expose it. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:29:56] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 0:53:52] [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 4:50:18] [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:11]

A procedure that is not the entry point can be declared at file scope. A single variable cannot currently be made file global by itself; it must first be enclosed in a local scope within file scope. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:30:09] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:41:38] [@jblow-2017-01-28-livestream-internationalization, 0:33:40] [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-while-tired, 1:43:22] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:08:57]

## Module scope

A module owns a scope isolated from the application's scope and from every other module. Imported module code receives a module scope of its own, and it cannot see the global scope of the program that imported it. A declaration in module scope cannot be seen outside its module. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:23:14] [@jblow-stream-2022-09-11-compiler-ez-claps, 2:21:12] [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:13]

A file brought in by `import` or `load` receives a file scope of its own, and it may export declarations into the global scope. An exported declaration also has an import declaration placed in the global or outer scope. The identifiers written inside a declaration resolve in file scope, while the storage of that declaration may lie in module scope or file scope, depending on the scope settings. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:24:25] [@jblow-stream-2019-01-29-compiler-bug-fixin-ah9eipcyae, 1:08:25] [@jblow-stream-2020-12-04-more-kompilerkleanup, 1:32:08]

## Identifier lookup

A name is looked up first in the scope where it is used. If that scope does not define it, the search moves outward through enclosing scopes in lexical order, up to the preload scope. Every statement has a parent scope. The enclosing scope of an identifier is where it begins resolving itself, while the enclosing scope of a declaration is the location where names pointing at it are found. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:54:31] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 0:32:25] [@jblow-stream-2019-10-01-compiler-programming-better-error-messages-amqgfrx98go, 0:21:06] [@jblow-stream-2020-12-04-more-kompilerkleanup, 1:37:37] [@raphael-luba-2026-05-14-jai-compiler-bug-smashing-party, 0:51:32]

Identifiers cannot all be known at parse time, since metaprograms can add declarations and text directives in a body can generate data structure members. A name missing from lookup is not reported as undeclared immediately, since further code may still be added. A scope that arbitrary code can add to from anywhere in the program needs to be marked, since otherwise the compiler cannot tell when it can compile that scope. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 0:56:52] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 1:11:42] [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:38:41]

A name that is undefined at its first occurrence may become defined later, because the order of loading code is not fixed. An undeclared identifier in a data scope is looked up again later. When no declaration for a name is visible, the compiler reports the name as undeclared. [@jblow-2015-04-20-hammering-font-code-1-2, 0:09:50] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 1:11:25] [@jblow-stream-2022-02-18-i-took-today-off-do-something, 1:17:41]

## Shadowing and redeclaration

Declaring a variable again in the same scope is an error. A declaration inside a nested subscope shadows the outer variable, and when a name exists in a distant scope and a closer one, the closer name is used. Locals may reuse the identifier of a global variable, and names in file scope cannot be shadowed. Shadowing a name produces a warning from the compiler. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 1:30:00] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 0:27:04] [@reddit-2025-05-16-why-dont-jai-users-share-their-msnst8y] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 0:28:33] [@hn-2023-09-03-focus-simple-fast-text-editor-written-37369003]

## Overloads and name collisions

Each scope holds names, and each name holds its overloads. If a scope already contains a name and another declaration with that name is added, compatible declarations are merged into one overload while incompatible ones stay separate. A procedure body can refer to a procedure whose overloads are declared further down the scope, but calling one of those later overloads is an error. When a non-procedure item is what an identifier resolves to, it hides same-named items a later import could supply. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 0:25:42] [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:12:21] [@jblow-2017-10-06-compiler-debugging-4, 1:03:02] [@jblow-stream-2019-09-04-working-that-compiler-stuff, 1:01:08]
