# Scopes and identifiers

Scopes, file and global scope, identifier lookup, shadowing and export.

## Scopes

Every block is a scope. Names declared inside it are not visible in the enclosing scope. A block written with braces inside a procedure needs no name. The following example is an empty unnamed scope.[1][2][3]

```jai
{ }
```

## Global scope

Declarations at global scope are not stack variables. Declarations in different files have no fixed order, and references between them are resolved over several passes when needed. A bare block is not allowed at global scope.[4][5][6]

An assignment cannot stand at global scope. In the example below, the declaration is accepted and the assignment is an error.[7]

```jai
a_thing: u8;
a_thing = 5;
```

## File scope

Every source file has one file scope, including a file that is imported or loaded, and it can also add declarations to the global scope. Declarations after `#scope_file` are private to their file and are not exposed through `import` or `load`.[8][9][10][11]

After `#scope_file`, `#scope_export` makes the following declarations visible to other files again.[12][13]

## Module scope

Every module has a scope of its own, sealed off from the application and from other modules. A declaration made after `#scope_module` cannot be seen from outside the module. Code imported from a module cannot see the global scope of the program that imports it.[14][15][16][17]

## Identifier lookup

A name is resolved by starting in the scope where it is used. If the current scope does not contain the name, lookup moves to the parent scope in lexical order.[18][19]

A name may refer to another identifier declared later in the same scope. A failed lookup is not reported as an undeclared identifier at once, since further code can still be introduced, and a name undefined at its first use may become defined afterward.[20][21][22][23]

Not every name is known when a file is parsed, because metaprograms and `#insert` can add declarations. A leading dot, as in `.NAME`, refers to an enum value when the context fixes the enum type.[24][25][26]

## Shadowing and redeclaration

Redeclaring a name in the same scope is an error. Before a declaration is added, the scope is searched for a matching identifier. A declaration in a nested scope shadows the outer variable instead, and a name present in both an outer scope and a nearer scope resolves to the nearer one.[27][28][29]

A name that resolves to something other than a procedure hides declarations of that name that are imported.[30]

A name that a program declares at its own scope wins over the same name a module it imports exports, whether it is a constant, a variable or a type: uses in the program find the program's own, and the import stays reachable through a namespace (`M :: #import "Math";`, then `M.PI`). Inside the module, the module's own declaration is used. A procedure does not hide the imported ones: they stay candidates of one [overload set](../procedures/overloading.md).[31][32]

## Overloads

A scope keeps all the overloads of a name together. Adding a procedure under a name the scope already holds adds an overload; other kinds of declaration cannot share a name. In imperative code, calling a procedure before an overload of it that the same body declares later is an error.[33][34][35]

## Imperative scopes

Statement order matters in an imperative scope: statements run from top to bottom. The compiler also processes them in order, because a later `#run` or `#if` can depend on constants declared before it.[36][37][38]

In an imperative scope, a variable must be declared before the statement that uses it. A procedure or constant declared in the scope may be used before its declaration.[39][40]

## Declarative scopes

Statements in a declarative scope, such as a top-level scope or a struct scope, carry no order relative to each other. A procedure placed in a declarative scope need not be defined before the statements that call it.[41][42]

## Data scopes

A data scope, such as the body of a struct or an enum, holds declarations and runs no code. Its declarations have no order. Inside a procedure, data scopes come from struct and enum declarations.[43][44][45]

A statement that would run at run time, such as a bare procedure call, is an error in a data scope. A procedure declared later in a data scope can still be used earlier in it.[46][47][48][49]

A `#run` directive inside a data scope is queued and runs separately from the other declarations. A name that is not yet known in a data scope is looked up again later.[50][51]

[1]: @jblow-2017-01-25-livestream-compiler-refactoring-cleanup 0:45:15
[2]: @tsoding-daily-2021-05-14-particle-simulation-opengl-offline-stream-04 3:26:53
[3]: @jblow-stream-2019-01-29-compiler-work-using-improvements 2:17:17
[4]: @jblow-stream-2019-09-04-lets-try-make-lockfree-data-structures 3:20:38
[5]: @jblow-2014-10-31-demo-base-language-compile-time-execution 0:18:32
[6]: @jblow-stream-2019-01-29-night-time-compiler-crash-fixes 0:40:39
[7]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:22:40
[8]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 1:29:56
[9]: @jblow-stream-2019-01-29-compiler-demo-small-features-improvements 1:24:25
[10]: @jblow-stream-2021-04-18-game-gramming-pro-edition 2:49:11
[11]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:30:09
[12]: @jblow-stream-2021-12-08-new-rewind-ui-streaming-as-long 4:50:18
[13]: @jblow-stream-2019-01-29-compiler-bug-fixin-ah9eipcyae 1:08:25
[14]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:23:14
[15]: @jblow-stream-2022-09-11-compiler-ez-claps 2:21:12
[16]: @jblow-stream-2021-04-18-game-gramming-pro-edition 2:49:13
[17]: @jblow-stream-2019-01-29-late-night-compiler-work 0:20:07
[18]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:54:31
[19]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 0:32:25
[20]: @jblow-2018-01-07-compiler-debugging 0:01:47
[21]: @jblow-2015-04-20-hammering-font-code-1-2 0:09:50
[22]: @jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk 1:11:42
[23]: @jblow-stream-2022-02-18-i-took-today-off-do-something 1:17:41
[24]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 0:56:52
[25]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:10:50
[26]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:26:11
[27]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 1:30:00
[28]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 0:36:23
[29]: @jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk 0:27:04
[30]: @jblow-stream-2019-09-04-working-that-compiler-stuff 1:01:08
[31]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 0:23:46
[32]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 1:37:32
[33]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:12:21
[34]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 0:25:42
[35]: @jblow-2017-10-06-compiler-debugging-4 1:03:02
[36]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:18:35
[37]: @jblow-stream-2019-01-29-night-time-compiler-improvement-stream 2:51:18
[38]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 4:11:35
[39]: @jblow-stream-2019-01-29-compiler-improvement-stream 0:17:32
[40]: @jblow-stream-2019-01-29-compiler-improvement-stream 1:19:52
[41]: @jblow-stream-2019-01-29-compiler-improvement-stream 1:28:09
[42]: @jblow-stream-2019-01-29-compiler-improvement-stream 0:18:25
[43]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:22:37
[44]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:22:51
[45]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:34:32
[46]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:21:12
[47]: @jblow-stream-2020-12-04-programming-compiler-improvementing 1:39:31
[48]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:41:14
[49]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:45:10
[50]: @jblow-stream-2019-11-06-chillaxed-compiler-working-stream 0:37:04
[51]: @jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk 1:11:25
