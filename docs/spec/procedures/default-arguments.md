# Default, named and optional arguments

Default values, named arguments and optional arguments.

## Default parameter values

A procedure parameter may carry a default, written in its declaration. The default follows `=` after the parameter's type. A pointer parameter may default to `null`. A default is an ordinary expression that is evaluated at each call that omits the argument, so it may read a variable or `context` (for example `allocator := context.allocator`). The declaration below gives a parameter of type `*[..]string` a default of `null` after a `bool` parameter.[1][2][3][4][5]

```jai
start_dumping_level_previews :: (only_newer: bool, level_names: *[..]string = null) {
```

A default may also be written with `:=` in a parameter list. The declaration below places a `:=` default after parameters that have types.[6]

```jai
divert_incoming_flows :: (manager: *Entity_Manager, pos: Vector3, diverter: *Entity, restart := false)
```

The defaults of a procedure are attached to that procedure, and a procedure type does not hold them. The language has no syntax for an optional argument that falls back to its type's default.[7][8]

## Optional arguments

An argument counts as optional if its declaration includes a default expression. When a call gives a value for an optional argument, that value is the one used. When a call omits it, an entry for it is added to the arguments passed to the procedure. Omitted optional arguments are supplied by the compiler, and the caller supplies every other argument. If the trailing arguments of a call are left out and their parameters declare defaults, each omitted parameter receives its own declared value.[9][10][11][12][13][14]

## Named arguments

A call can pass a named argument, written with `=`. The arguments of one call may be given in an order that differs from the order in which the parameters are declared. Named arguments may appear after varargs arguments. A positional argument after a named one fills the parameter that follows the named one. Argument mapping is determined per overload of the called procedure.[15][16][17][18][19][20]

Supplying one parameter both by position and by name is an error. A named argument whose name matches no parameter of the called procedure is rejected.[21][22]

## Struct parameter defaults

Structures can have default parameters. When an instantiation supplies an argument for a struct parameter that has a default, that argument replaces the default. A constant struct literal can be a default argument. When an instantiation leaves out a struct parameter that has a default, the parameter takes that value. The example below creates one value with an explicit argument and one with none.[23][24][25][26][27]

```jai
p1: Has_One_Default_One_Param(5)
p2: Has_One_Default_One_Param;
```

[1]: @jblow-2015-03-10-arguments-return-values 0:02:39
[2]: @jblow-stream-2026-06-25-delivering-value-people 1:16:20
[3]: @jblow-stream-2025-03-05-finishing-reading-this-long-article-then 0:50:14
[4]: @jblow-2015-05-08-replacing-printf-part-2 1:57:19
[5]: @jblow-stream-2025-04-06-delivering-value-playtesters 0:12:34
[6]: @jblow-stream-2025-09-29-kick-out-jams 0:15:32
[7]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 1:47:55
[8]: @jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm 2:38:24
[9]: @jblow-stream-2021-06-21-morning-bugsnax 0:30:21
[10]: @jblow-stream-2019-09-04-compiler-bug-divestment-program 1:05:56
[11]: @jblow-stream-2019-01-29-demo-constructors-destructors 1:07:03
[12]: @jblow-2015-03-10-arguments-return-values 0:02:50
[13]: @jblow-2015-03-10-arguments-return-values 0:03:08
[14]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him 2:06:13
[15]: @jblow-2015-03-10-arguments-return-values 0:10:02
[16]: @jblow-2015-03-10-arguments-return-values 0:20:37
[17]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:20:48
[18]: @jblow-2015-03-10-arguments-return-values 0:20:51
[19]: @rluba/jaison
[20]: @jblow-stream-2020-06-22-programming-discussion-speed-w-special-guest 1:05:38
[21]: @jblow-2015-03-10-arguments-return-values 0:08:36
[22]: @jblow-2015-03-10-arguments-return-values 0:08:54
[23]: @tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai 1:30:52
[24]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:58:59
[25]: @jblow-stream-2019-01-29-game-engine-programming-particles 0:34:16
[26]: @jblow-2018-09-23-game-engine-programming-particle-system-features 0:29:41
[27]: @jblow-stream-2019-01-29-robustness-weird-polymorphism-cases 2:58:31
