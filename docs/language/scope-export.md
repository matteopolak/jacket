# Scope export and visibility

Exporting declarations from a scope and what is visible where.

## Export scope

The language has a separate export scope for module declarations. A declaration in that scope is visible to whatever code exports it. Export declarations perform exporting, and the step that adds a declaration to a scope does not. A declaration that has not been exported earlier is exported when it is used. [@jblow-stream-2021-06-24-bugsnax-little-old-place-where, 1:03:13] [@jblow-2018-05-29-scope-speed-up-part-4, 1:00:07] [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:16] [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js, 1:53:09]

## Default visibility

Declarations are public unless another visibility setting applies. A declaration in the public or export scope is exported into its parent scope. [@jblow-2017-01-22-demo-renamers-static-if, 0:26:15]

## Exporting overloads

Exporting an overload exports every member of its overload set, so the export applies to the set as a whole rather than to a single declaration in it. [@jblow-2018-06-01-livestream-early-morning-bug-fixes-30, 0:13:29]

## Exported values

When the values of the current scope are exported, assigning to a name assigns the field of the same name within the flag context. [@tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments, 0:52:32]

## Visibility through import and load

Restoring the public scope makes the code after it available to `import` and `load`, and not the code before it. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:30:17]
