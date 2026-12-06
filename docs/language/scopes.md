# Scopes and identifiers

Scopes, file and global scope, identifier lookup, shadowing and export.

## Scopes

A block and a scope are treated as roughly synonymous. Names declared inside an explicit scope stay confined to it and do not appear in the enclosing scope. A scope opened with curly braces inside a procedure has no name. The following example shows an unnamed scope made of nothing but a pair of braces. [@jblow-2017-01-25-livestream-compiler-refactoring-cleanup, 0:45:15] [@tsoding-daily-2021-05-14-particle-simulation-opengl-offline-stream-04, 3:26:53] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 2:17:17]

```jai
{ }
```

## Global scope

Declarations at global scope are not stack variables. Global scopes spanning several files have no fixed order, and references between them are resolved over multiple passes when needed. Sub-blocks are illegal at global scope. [@jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures, 3:20:38] [@jblow-2014-10-31-demo-base-language-compile-time-execution, 0:18:32] [@jblow-stream-2019-01-29-night-time-compiler-crash-fixes, 0:40:39]

Assignments placed directly at global scope are not currently supported. The example below shows a declaration followed by such an assignment. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:22:40]

```jai
a_thing: u8;
a_thing = 5;
```

## File scope

Every source file supplies exactly one file scope. A file that is imported or loaded has its own file scope, and it may place declarations into the global scope. Identifiers not explicitly exported live in file scope and are not visible to code in other files. Code that follows `Scope file` stays private to its file and is not exposed through `import` or `load`. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:29:56] [@jblow-stream-2019-01-29-compiler-demo-small-features-improvements, 1:24:25] [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:11] [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:30:09]

A declaration in file scope is visible in other files only when `#scope export` is applied to it, and an exported declaration also receives an import declaration in the global or enclosing scope. The `#file_scope` directive limits visibility. A folder has no scope comparable to a file scope, and names in file scope cannot be shadowed. [@jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long, 4:50:18] [@jblow-stream-2019-01-29-compiler-bug-fixin-ah9eipcyae, 1:08:25] [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 2:46:20] [@jblow-stream-2019-01-29-compiler-work-using-improvements, 1:41:38] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 0:28:33]

## Module scope

Every module owns a scope sealed off from the application's scope and from other modules, and a declaration in module scope cannot be seen from code outside that module. Code imported from a module receives its own module scope and has no view of the global scope of the importing program. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:23:14] [@jblow-stream-2022-09-11-compiler-ez-claps, 2:21:12] [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:13] [@jblow-stream-2019-01-29-late-night-compiler-work, 0:20:07]

## Identifier lookup

A name is resolved by starting in the scope where it is used. If the current scope does not contain the name, lookup moves to the parent scope in lexical order. [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:54:31] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope, 0:32:25]

A name may refer to another identifier declared later in the same scope. A failed lookup is not reported as an undeclared identifier at once, since further code can still be introduced, and a name undefined at its first use may become defined afterward. [@jblow-2018-01-07-compiler-debugging, 0:01:47] [@jblow-2015-04-20-hammering-font-code-1-2, 0:09:50] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 1:11:42] [@jblow-stream-2022-02-18-i-took-today-off-do-something, 1:17:41]

At parse time, identifiers cannot all be known, since metaprograms can introduce declarations and generated members come from body text directives. Another constant context may use a constant identifier. A unary `.` identifier refers to an enum value whenever context fixes the enum type. [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope, 0:56:52] [@jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon, 2:10:50] [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:26:11]

## Shadowing and redeclaration

Redeclaring a name in the same scope is an error. Before a declaration is added, the scope is searched for a matching identifier. A declaration in a nested scope shadows the outer variable instead, and a name present in both an outer scope and a nearer scope resolves to the nearer one. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 1:30:00] [@jblow-stream-2019-01-29-compiler-refactor-optimization-scope, 0:36:23] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 0:27:04]

A shadowed name produces a compiler warning. An identifier that resolves to a non-procedure item hides same-named entries that might be imported afterwards. [@hn-2023-09-03-focus-simple-fast-text-editor-written-37369003] [@jblow-stream-2019-09-04-working-that-compiler-stuff, 1:01:08]

A name that a program declares at its own scope wins over the same name a module it imports exports, whether it is a constant, a variable, a type or a procedure: uses in the program find the program's own, and the import stays reachable through a namespace (`M :: #import "Math";`, then `M.PI`). Inside the module, the module's own declaration is used.

## Overloads

A scope keeps its names in a collection, and every name keeps the overloads attached to it. Adding a name that the scope already holds merges compatible declarations into one overload, and incompatible declarations are not combined. A procedure body may refer to a procedure whose overloads come later in the scope, but calling a procedure with overloads declared later is an error. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 0:12:21] [@jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well, 0:25:42] [@jblow-2017-10-06-compiler-debugging-4, 1:03:02]

## Imperative scopes

Statement order is significant in an imperative scope: statements are read from top to bottom and take effect in that order. Processing an imperative scope in sequence is required, because a `#run` placed later or an `if` condition can depend on constants declared before it. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:18:35] [@jblow-stream-2019-01-29-night-time-compiler-improvement-stream, 2:51:18] [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 4:11:35]

In an imperative scope, a procedure must be defined before the statement that uses it. Types and procedures cannot all be defined inside one imperative scope, since types cannot be forward declared. [@jblow-stream-2019-01-29-compiler-improvement-stream, 0:17:32] [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:19:52]

## Declarative scopes

Statements in a declarative scope, such as a top-level scope or a struct scope, carry no order relative to each other. A procedure placed in a declarative scope need not be defined before the statements that call it. [@jblow-stream-2019-01-29-compiler-improvement-stream, 1:28:09] [@jblow-stream-2019-01-29-compiler-improvement-stream, 0:18:25]

## Data scopes

A data scope holds declarations and does not execute code at runtime. Declarations in a data scope do not follow any order relative to one another. Most data scopes that appear inside procedures are introduced by enum or struct declarations. [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:22:37] [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 1:22:51] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:34:32]

Runtime-code statements are illegal inside data scopes, since nothing defines when they would execute, and type inference rejects any imperative statement found inside one. A bare call to a procedure is not permitted as a statement within a data scope. A procedure that appears later in a data scope may still be called from earlier in it. [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:21:12] [@jblow-stream-2020-12-04-programming-compiler-improvementing, 1:39:31] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:41:14] [@jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring, 1:45:10]

A `#run` directive inside a data scope is queued and runs separately from other declarations. An identifier that is undeclared within a data scope receives a second lookup at a later point. [@jblow-stream-2019-11-06-chillaxed-compiler-working-stream, 0:37:04] [@jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk, 1:11:25]
