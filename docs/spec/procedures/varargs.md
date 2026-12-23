# Variadic arguments

Variadic parameters, spreading arrays into arguments and `..`.

## Declaration

A procedure can declare variadic arguments with `args:.. Any`, where `..` precedes the type. The example below declares a procedure with a string parameter followed by a variadic parameter named `args`.[1][2]

```jai
command_output :: (format: string, args:.. Any)
```

## Array representation

The arguments passed for a variadic parameter are collected into an array on the stack, whose count is known at compile time. When there are none, or the element type has size zero, the array is empty and its data pointer is null.[3][4][5][6]

## Argument matching

When a call to a variadic procedure is type checked, the compiler sorts the arguments into their positions and determines which of them belong to the variadic list. Arguments beyond the named parameters are collected into the array.[7][8]

## Spreading with `..`

`..` before an array passes the array's elements as the variadic arguments, also for polymorphic structs and procedures. It is allowed only for the variadic parameter, in any argument order; `..` before an argument for another parameter is an error.[9][10][11]

## Restrictions

A procedure can have at most one variadic parameter, and it must be the last parameter that has no default value. A variadic type cannot be used as a return type. Parameters with default values may follow the variadic parameter; a call that omits them uses the defaults, and they can be given by name, as in `log(format, ..args, flags = .WARNING)`.[12][13][14][15]

[1]: @jblow-stream-2023-06-29-try-editor-shnfl0cvy4c 0:03:17
[2]: @jblow-2017-01-31-game-engine-programming-console-commands-cool 0:30:10
[3]: @jblow-2018-02-09-better-procedure-calls-1 0:11:25
[4]: @jblow-stream-2021-07-02-making-thing 1:22:08
[5]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:24:27
[6]: @jblow-stream-2021-03-22-making-gains 1:08:14
[7]: @jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re 1:24:14
[8]: @jblow-2015-03-10-arguments-return-values 0:18:14
[9]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 0:42:00
[10]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 0:47:31
[11]: @jblow-stream-2021-06-21-morning-bugsnax 0:03:38
[12]: @jblow-stream-2021-04-28-compilerino 2:20:30
[13]: @jblow-stream-2021-07-02-making-thing 1:15:22
[14]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 3:31:21
[15]: @jblow-stream-2019-01-29-super-stream-sunday-launcher-box 2:23:51
