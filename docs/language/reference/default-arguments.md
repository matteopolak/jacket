# Default, named and optional arguments

Default values, named arguments and optional arguments.

## Default parameter values

A procedure parameter can have a default value, which is given in its declaration with `=` in the parameter list. [@jblow-stream-2026-06-25-delivering-value-people, 1:16:20] [@jblow-stream-2026-07-08-mirror-beam-stream-maybe-pizza, 1:59:26]

```jai
position_or_id_would_conflict :: (manager: *Entity_Manager, pos: Vector3, id: Pid, to_ignore: *Move_Transaction = null) -> bool
```

A default value can also be given with `:=`. [@jblow-stream-2025-09-29-kick-out-jams, 0:15:32] [@jblow-stream-2022-08-29-river-diversion-stuff-hope-i-dont, 0:53:12]

```jai
divert_incoming_flows :: (manager: *Entity_Manager, pos: Vector3, diverter: *Entity, restart := false)
```

A default argument value must be a constant. [@jblow-2015-05-08-replacing-printf-part-2, 1:57:19] The compiler identifies a default argument by checking whether the argument declaration has an expression. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:57:15] Default argument information belongs to each individual procedure rather than to its procedure type. [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:47:55]

Using an enum as a procedure's default argument does not work. [@jblow-2017-02-07-compiler-debugging-x64-stuff-implicit-cast, 3:46:26] Jai does not yet support struct literals as default arguments. [@jblow-stream-2019-01-29-game-engine-programming-particles, 0:34:16]

## Optional arguments

An argument is optional when its declaration has an expression in the expression slot. [@jblow-stream-2021-06-21-morning-bugsnax, 0:30:21] When an optional argument is passed, the value supplied for it is used. [@jblow-stream-2019-09-04-compiler-bug-divestment-program, 1:05:56] When an optional argument is omitted, the compiler inserts its default into the argument list of the call. [@jblow-stream-2019-09-04-compiler-bug-divestment-program, 1:05:56] A call may leave out an argument that has a default value. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:06:13]

Jai has no syntax for an optional argument whose default is the default value of its type. [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:38:24]

## Named arguments

A procedure can be called with named arguments. [@jblow-2017-01-29-game-engine-programming-mesh-vbos, 1:57:52] Named arguments may appear after varargs arguments. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:20:48] During call resolution, the arguments are sorted and each one is matched to an expected argument of the procedure, and this matching differs between overloads. [@jblow-stream-2020-06-22-programming-discussion-speed-w-special-guest, 1:05:38]

## Struct parameter defaults

A struct may declare parameters with default values. [@tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai, 1:30:52] When an instantiation omits a parameter that has a default, the parameter is initialized from that default. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 2:58:31] An argument given during instantiation replaces the default value. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 2:58:59]

```jai
p1: Has_One_Default_One_Param(5)
p2: Has_One_Default_One_Param;
p3: Has_One_Default_Two_Params(7);
```

A struct created by filling in the parameters of a polymorphic struct keeps each set parameter's value in constant storage. [@tsoding-daily-2026-01-20-type-reflections-jai, 0:59:09]
