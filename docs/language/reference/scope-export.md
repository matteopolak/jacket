# Scope export and visibility

Exporting declarations from a scope and what is visible where.

## Default visibility

By default, a declaration is public and is exported into its parent scope. [@jblow-2017-01-28-livestream-application-programming-menu, 0:05:11] [@jblow-2017-01-22-demo-renamers-static-if, 0:26:15]

## Export declarations

Exporting is performed by export declarations. [@jblow-2018-05-29-scope-speed-up-part-4, 1:00:07]

A declaration that is marked for export is tracked separately from one that has already been exported. [@jblow-stream-2019-01-29-morning-bug-fix, 0:21:57]

A declaration that has not been exported is exported when it is used. [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js, 1:53:09]

When an overload is exported, every declaration on its overload list is exported. [@jblow-2018-06-01-livestream-early-morning-bug-fixes-30, 0:13:29]

## Export scope

The language has a separate export scope for module declarations. [@jblow-stream-2021-06-24-bugsnax-little-old-place-where, 1:03:13]

Declarations in the export scope are visible to whoever exports them. [@jblow-stream-2021-04-18-game-gramming-pro-edition, 2:49:16]

## Public scope

Restoring the public scope makes the code that follows it available to `import` and `load`. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:30:17]
