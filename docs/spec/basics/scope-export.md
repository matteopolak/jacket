# Scope export and visibility

Exporting declarations from a scope and what is visible where.

## Export into the parent scope

Declarations are public by default: a file's top-level declarations are visible to the code that loads or imports the file. `#scope_file` and `#scope_module` narrow that, and `#scope_export` makes the declarations after it public again. When a procedure name is exported, all of its overloads are exported.[1][2][3]

## Visibility

Exported declarations are visible to whoever imports or loads the file that holds them. After `#scope_export`, the code that follows is available to `import` and `load` again.[4][5]

[1]: @jblow-2017-01-22-demo-renamers-static-if 0:26:15
[2]: @jblow-stream-2021-06-24-bugsnax-little-old-place-where 1:03:13
[3]: @jblow-2018-06-01-livestream-early-morning-bug-fixes-30 0:13:29
[4]: @jblow-stream-2021-04-18-game-gramming-pro-edition 2:49:16
[5]: @steven-mccauley-2026-11-22-learning-jai-programming-episode-5 0:30:17
