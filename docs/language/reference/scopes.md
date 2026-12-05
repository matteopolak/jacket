# Scopes and identifiers

Scopes, file and global scope, identifier lookup, shadowing and export.

## Identifiers

Whitespace has no effect on identifiers. [@valigo-2025-01-17-releasing-else-return-macros-today, 4:08:26]

Code may refer to an identifier anywhere, including a struct's internal member, without dereferencing the struct. [@jblow-stream-2021-11-14-pre-dinner-compiler-fixing, 0:46:41]

A unary `.` name can refer to an enum value when the context makes the enum type clear. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:26:11]

## Enclosing scopes

The enclosing scope of an identifier is the scope it uses to resolve itself. [@jblow-stream-2020-12-04-more-kompilerkleanup, 1:37:37]

The enclosing scope of a declaration is the scope where the name referring to that declaration is found. [@jblow-stream-2020-12-04-more-kompilerkleanup, 1:37:37]

Each statement belongs to a parent scope. [@raphael-luba-2026-05-14-jai-compiler-bug-smashing-party, 0:51:32]

A procedure with a null parent belongs to no program scope. [@jblow-stream-2019-09-04-4th-compily-compiler-programming-xkf9n3f5lby, 1:19:00]

## Scope kinds

A block and a scope are treated as nearly interchangeable. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:45:15]

A scope opened with curly braces inside a procedure has no name. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 2:17:17]

```jai
{ }
```

Variables made inside an explicit scope never appear in the enclosing scope. [@tsoding-daily-2021-05-14-particle-simulation-opengl-offline-stream-04, 3:26:53]

If code can be inserted into a scope from any part of the program, the compiler cannot determine when that scope is ready to compile unless the scope is marked. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 1:38:41]

## Names and overloads

Each scope holds a set of names, and each name keeps the overloads attached to it. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:12:21]

When adding a declaration, the scope it belongs to must be specified. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 1:30:16]

Adding a name that a scope already contains combines compatible declarations into an overload, while incompatible declarations are not combined. [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 0:25:42]

## Identifier lookup

Resolution of a name begins in the scope where the name appears, and if the name is absent from the current scope, the lookup continues in the parent scope and moves outward through enclosing scopes. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:54:31] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:21:36]

A name missing from a lookup is not reported as undeclared at once, but is looked up again later, since later code may still add it. [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 1:11:42] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 1:11:25]

A reference to a name with no declaration in scope is reported as an undeclared identifier. [@jblow-stream-2022-02-18-i-took-today-off-do-something, 1:17:41]

A name that is undefined where it is first used may be defined later, since code can arrive in any order, and within a single scope a reference may point at a declaration that appears later in that scope. [@jblow-2015-04-20-hammering-font-code-1-2, 0:09:50] [@jblow-2018-01-07-compiler-debugging, 0:01:47]

The body of a procedure may reference another procedure whose later overloads appear further down the scope, but calling it through one of those later overloads is an error. [@jblow-2017-10-06-compiler-debugging-4, 1:03:02]

During parsing, the compiler cannot know all identifiers, because metaprograms may add declarations and body text directives may generate data structure members. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 0:56:52]

When an identifier is no longer defined, the compiler can report the places that need to be changed. [@tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai, 3:49:17]

An identifier resolves to a declaration, and that declaration may have an import link. [@jblow-stream-2019-09-04-compiler-speedup-dont-queue-import-links, 1:24:30]

## Shadowing

A name visible from a distant scope and also declared in a nearer scope resolves to the nearer declaration, and a declaration in a nested scope shadows the outer variable. [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 0:27:04] [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 1:30:00]

An identifier that resolves to something other than a procedure shadows any same-named items that could be imported later. [@jblow-stream-2019-09-04-working-that-compiler-stuff, 1:01:08]

A shadowed name produces a compiler warning. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37369003]

The compile-time checks flag a new declaration written where the author meant to assign to an outer variable. [@jblow-stream-2019-01-29-game-engine-programming-compile-time-checks, 0:14:16]

## Global scope

Declarations at global scope are never stack variables. [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 3:20:38]

Sub-blocks are not legal at global scope. [@jblow-stream-2019-01-29-night-time-compiler-crash-fixes, 0:40:39]

A loose data assignment is not supported at global scope, as the example below shows. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:22:40]

```jai
a_thing: u8;
a_thing = 5;
```

Global scopes spanning several files have no ordering among their declarations, and references are resolved in multiple passes when required. [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:18:32]

## File scope

Each source file has exactly one file scope. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:29:56]

Folders have no scope equivalent to a file scope. [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:41:38]

Code placed after `Scope file` is private to its file and invisible to `import` and `load`, and declarations at file scope are confined to their own file. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:30:09] [@jblow-2017-01-22-demo-renamers-static-if, 0:25:27]

A file-scoped declaration is visible in another file only once it is exported through `#scope export`. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 4:50:18]

Identifiers that are not explicitly exported are placed in file scope. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope-uoqc8hdpppk, 0:53:52]

Each imported or loaded file has a file scope of its own, and exported items can be placed into the global scope. [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:24:25]

Each exported declaration also receives an import declaration, placed in the global scope or an outer scope. [@jblow-stream-2019-01-29-compiler-bug-fixin-ah9eipcyae, 1:08:25]

A name used in a declaration that sits in a file resolves against file scope. [@jblow-stream-2020-12-04-more-kompilerkleanup, 1:32:08]

Where the declaration is stored depends on the configured settings and can be module scope or file scope. [@jblow-stream-2020-12-04-more-kompilerkleanup, 1:32:08]

A name declared at file scope cannot be shadowed. [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 0:28:33]

A single variable cannot be made file global unless it is wrapped in a local scope inside file scope. [@jblow-stream-2021-03-21-compiler-attacc-bacc-end-while-tired, 1:43:22]

A procedure that is not an entry point can be declared at file scope. [@jblow-2017-01-28-livestream-internationalization, 0:33:40]

## Module scope

Every module has a scope of its own, sealed off from the application and from other modules, and the importing program's global declarations are invisible from inside it. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:23:14] [@jblow-stream-2022-09-11-compiler-ez-claps, 2:21:12]

A declaration in module scope cannot be seen from outside its module. [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:13]

## Data scopes

A data scope holds declarations, and no code runs in it at runtime. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:22:37]

Runtime-code statements are illegal in a data scope, since no moment is defined at which they could run. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:21:12]

Inside a procedural scope, a data scope can be introduced, usually through enum or struct declarations. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:34:32]

Declarations in a data scope have no order relative to one another. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:22:51] [@jblow-stream-2019-01-29-night-time-compiler-improvement-stream, 2:51:18]

An imperative statement placed in a data scope is refused by the compiler during type inference. [@jblow-stream-2020-12-04-programming-compiler-improvementing, 1:39:31]

A procedure call cannot stand alone as a line inside a data scope. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:41:14]

Inside a data scope, a call may target a procedure defined further down that same scope. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:45:10]

A `#run` directive placed in a data scope is queued by itself for execution. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 0:37:04]

Within a data scope, only queued declarations undergo type checking, and unqueued declarations are skipped. [@jblow-stream-2019-09-04-compiler-speedup-dont-queue-import-links-ljrnbhngfi, 0:18:52]

Iterators cannot be inserted into a data scope. [@jblow-2018-05-29-scope-speedup-part-2, 0:42:18]

## Statement order

Procedural scopes run their statements in written order, from top to bottom. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:18:35]

Imperative scopes are processed in order, since a later `#run` directive or `if` test can rely on a constant set further up in the scope. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 4:11:35]

Statement order matters in an imperative scope. [@jblow-stream-2019-01-29-night-time-compiler-improvement-stream, 2:51:18]

In an imperative scope, an earlier item generally has to be inferred before a later item that depends on it. [@jblow-stream-2023-07-20-compiler-situation, 1:24:17]

In an imperative scope, a procedure has to be declared ahead of any statement that calls it. [@jblow-stream-2019-01-29-compiler-improvement-stream, 0:17:32]

Types and procedures cannot all be placed in an imperative scope, since types cannot be forward declared. [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:19:52]

In a declarative scope, such as the top level or a struct, the statements are unordered among themselves, each can advance through the compiler stages independently, and a procedure does not have to precede the statements that call it. [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:28:09] [@jblow-stream-2019-01-29-compiler-improvement-stream, 0:18:25]

## Constants

Constant declarations in an imperative scope do not necessarily depend on the order of statements, and a constant may be referenced earlier in an imperative scope than the statement that declares it. [@jblow-stream-2019-01-29-night-time-compiler-improvement-stream, 2:51:28] [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:45:20]

A constant identifier may appear in places that themselves require a constant. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:10:50]

A constant identifier is accepted as the sole right-hand value of a comma-separated assignment, even when it reaches a literal only through other identifiers. [@jblow-2017-12-20-compiler-debugging-simplification-nov-27, 0:21:58]
