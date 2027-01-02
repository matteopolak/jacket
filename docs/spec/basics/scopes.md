# Scopes and identifiers

A scope is the region of a program in which a name is visible: a block, a file, a module or the global scope.

## Scopes

Every block is a scope, and names declared inside it are not visible in the enclosing scope. A block written with braces inside a procedure needs no name, and it may be empty.[1][2][3]

```jai
{ }
```

## Global scope

Declarations at global scope are not stack variables. Declarations in different files have no fixed order, and references between them are resolved over several passes when needed. A bare block is not allowed at global scope.[4][5][6]

An assignment cannot stand at global scope either. Here the declaration is accepted and the assignment is an error.[7]

```jai
a_thing: u8;
a_thing = 5;
```

## File scope

Every source file has one file scope, including a file that is imported or loaded, and it can also add declarations to the global scope. Declarations after `#scope_file` are private to their file and are not exposed through `import` or `load`.[8][9][10][11] After `#scope_file`, `#scope_export` makes the following declarations visible to other files again.[12][13]

## Module scope

Every module has a scope of its own, sealed off from the application and from other modules. A declaration made after `#scope_module` cannot be seen from outside the module, and code imported from a module cannot see the global scope of the program that imports it.[14][15][16][17]

## Export and visibility

Declarations are public by default: a file's top-level declarations are visible to the code that loads or imports the file. `#scope_file` and `#scope_module` narrow that, and `#scope_export` makes the declarations after it public again. When a procedure name is exported, all of its overloads are exported.[18][19][20]

Exported declarations are visible to whoever imports or loads the file that holds them, so the code that follows `#scope_export` is available to `import` and `load` again.[21][22]

## Identifier lookup

A name is resolved by starting in the scope where it is used. If the current scope does not contain the name, lookup moves to the parent scope in lexical order.[23][24]

A name may refer to another identifier declared later in the same scope. A failed lookup is not reported as an undeclared identifier at once, since further code can still be introduced, so a name undefined at its first use may become defined afterward.[25][26][27][28]

For the same reason, not every name is known when a file is parsed: metaprograms and `#insert` can add declarations. A leading dot, as in `.NAME`, refers to an enum value when the context fixes the enum type.[29][30][31]

## Shadowing and redeclaration

Redeclaring a name in the same scope is an error, and the scope is searched for a matching identifier before a declaration is added. A declaration in a nested scope shadows the outer variable instead, and a name present in both an outer scope and a nearer scope resolves to the nearer one.[32][33][34]

A name that resolves to something other than a procedure hides declarations of that name that are imported.[35]

A name that a program declares at its own scope wins over the same name a module it imports exports, whether it is a constant, a variable or a type. Uses in the program find the program's own, and the import stays reachable through a namespace (`M :: #import "Math";`, then `M.PI`). Inside the module, the module's own declaration is used. A procedure does not hide the imported ones: they stay candidates of one [overload set](../procedures/overloading.md).[36][37]

## Overloads

A scope keeps all the overloads of a name together. Adding a procedure under a name the scope already holds adds an overload, while other kinds of declaration cannot share a name. In imperative code, calling a procedure before an overload of it that the same body declares later is an error.[38][39][40]

## Imperative scopes

Statement order matters in an imperative scope: statements run from top to bottom. The compiler also processes them in order, because a later `#run` or `#if` can depend on constants declared before it.[41][42][43] A variable must therefore be declared before the statement that uses it, while a procedure or constant declared in the scope may be used before its declaration.[44][45]

## Declarative scopes

Statements in a declarative scope, such as a top-level scope or a struct scope, carry no order relative to each other, so a procedure placed there need not be defined before the statements that call it.[46][47]

## Data scopes

A data scope, such as the body of a struct or an enum, holds declarations and runs no code, and its declarations have no order. Inside a procedure, data scopes come from struct and enum declarations.[48][49][50]

A statement that would run at run time, such as a bare procedure call, is an error in a data scope. A procedure declared later in a data scope can still be used earlier in it.[51][52][53][54]

A `#run` directive inside a data scope is queued and runs separately from the other declarations. A name that is not yet known in a data scope is looked up again later.[55][56]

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
[18]: @jblow-2017-01-22-demo-renamers-static-if 0:26:15
[19]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 1:03:13
[20]: @jblow-2018-06-01-livestream-early-morning-bug-fixes-30 0:13:29
[21]: @jblow-stream-2021-04-18-game-gramming-pro-edition 2:49:16
[22]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:30:17
[23]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:54:31
[24]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 0:32:25
[25]: @jblow-2018-01-07-compiler-debugging 0:01:47
[26]: @jblow-2015-04-20-hammering-font-code-1-2 0:09:50
[27]: @jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk 1:11:42
[28]: @jblow-stream-2022-02-18-i-took-today-off-do-something 1:17:41
[29]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 0:56:52
[30]: @jblow-stream-2021-11-25-compiler-work-sorry-fake-news-marathon 2:10:50
[31]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 0:26:11
[32]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 1:30:00
[33]: @jblow-stream-2019-01-29-compiler-refactor-optimization-scope 0:36:23
[34]: @jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk 0:27:04
[35]: @jblow-stream-2019-09-04-working-that-compiler-stuff 1:01:08
[36]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 0:23:46
[37]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 1:37:32
[38]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 0:12:21
[39]: @jblow-stream-2019-09-04-compiler-programming-over-hotel-wifi-well 0:25:42
[40]: @jblow-2017-10-06-compiler-debugging-4 1:03:02
[41]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:18:35
[42]: @jblow-stream-2019-01-29-night-time-compiler-improvement-stream 2:51:18
[43]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 4:11:35
[44]: @jblow-stream-2019-01-29-compiler-improvement-stream 0:17:32
[45]: @jblow-stream-2019-01-29-compiler-improvement-stream 1:19:52
[46]: @jblow-stream-2019-01-29-compiler-improvement-stream 1:28:09
[47]: @jblow-stream-2019-01-29-compiler-improvement-stream 0:18:25
[48]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:22:37
[49]: @understanding-types-time-2026-11-20-learning-jai-programming-episode-4 1:22:51
[50]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:34:32
[51]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:21:12
[52]: @jblow-stream-2020-12-04-programming-compiler-improvementing 1:39:31
[53]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:41:14
[54]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 1:45:10
[55]: @jblow-stream-2019-11-06-chillaxed-compiler-working-stream 0:37:04
[56]: @jblow-stream-2019-01-29-compiler-work-using-improvements-z6tkjsk0ixk 1:11:25
