# Declarations and constants

Variable and constant declarations, type inference, initialization, scope and identifiers.

Constant declarations use `::`, while mutable declarations use `:=`. [@handmade-2]

A declaration using `foo : int = 5` defines an integer. [@reddit-114]

A declaration using `foo := 5` infers an integer type. [@reddit-114]

A declaration using `foo :: 5` defines a constant with an inferred integer type. [@reddit-114]

A constant declaration uses a second colon after its type, as in `foo : int : 5`. [@community-videos-4, 0:02:26] [@reddit-114]

```jai
foo : int : 5 // is a constant integer
```

Identifiers declared with `:=` are constant when their right-hand expression is constant. [@stream-archives-76, 2:58:05]

A declaration with a non-constant right-hand expression cannot be declared constant. [@stream-archives-76, 2:58:05]

## Declaration order and initialization

Declarations can appear in any order. [@stream-archives-80, 0:56:39]

A constant declared later in an imperative scope can be used earlier in that scope. [@stream-archives-12, 2:45:20]

Imperative scopes are processed in order when a later `#run` directive or `if` condition may depend on a constant defined earlier in the scope. [@stream-archives-64, 4:11:35]

Variables are initialized by default unless the programmer opts out. [@stream-archives-55, 1:51:00]

Default booleans are `false`, default integers are zero, and default strings are empty. [@community-videos-7, 1:41:50]

A declaration outside an imperative scope can only be initialized with a constant value. [@stream-archives-68, 0:04:15]
