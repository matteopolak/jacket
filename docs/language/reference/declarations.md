# Declarations and constants

Variable and constant declarations, type inference, initialization, scope and identifiers.

Constant declarations use `::`, while mutable declarations use `:=`. [@handmade-deciding-upon-odins-general-declaration-syntax-hmn-02]

A declaration using `foo : int = 5` defines an integer. [@reddit-2020-05-01-jai-faq-gbp7bv]

A declaration using `foo := 5` infers an integer type. [@reddit-2020-05-01-jai-faq-gbp7bv]

A declaration using `foo :: 5` defines a constant with an inferred integer type. [@reddit-2020-05-01-jai-faq-gbp7bv]

A constant declaration uses a second colon after its type, as in `foo : int : 5`. [@valigo-2026-05-19-world-not-ready-jai, 0:02:26] [@reddit-2020-05-01-jai-faq-gbp7bv]

```jai
foo : int : 5 // is a constant integer
```

Identifiers declared with `:=` are constant when their right-hand expression is constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 2:58:05]

A declaration with a non-constant right-hand expression cannot be declared constant. [@jblow-stream-2020-12-03-programming-compiler-stuff-not-enough-sleep, 2:58:05]

## Declaration order and initialization

Declarations can appear in any order. [@jblow-stream-2019-01-29-compiler-programming-splitting-atom-table-remove, 0:56:39]

A constant declared later in an imperative scope can be used earlier in that scope. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 2:45:20]

Imperative scopes are processed in order when a later `#run` directive or `if` condition may depend on a constant defined earlier in the scope. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 4:11:35]

Variables are initialized by default unless the programmer opts out. [@jblow-stream-2023-06-09-compilerrrrrr, 1:51:00]

Default booleans are `false`, default integers are zero, and default strings are empty. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 1:41:50]

A declaration outside an imperative scope can only be initialized with a constant value. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-2, 0:04:15]
