# Variadic arguments

Variadic parameters, spreading arrays into arguments and `..`.

A variadic parameter is written with `..` before its type. [@jblow-stream-2023-06-29-try-editor-shnfl0cvy4c, 0:03:17]

```jai
command_output :: (format: string, args:.. Any)
```

## Declaration rules

A procedure may have only one variadic parameter, and that parameter must be its last parameter. [@jblow-stream-2021-04-28-compilerino, 2:20:30] [@jblow-stream-2021-07-02-making-thing, 1:15:22]

## Varargs array

Variadic arguments are gathered into a single array. [@jblow-2018-02-09-better-procedure-calls-1, 0:11:25] The array that holds them lives on the stack. [@jblow-stream-2021-07-02-making-thing, 1:22:08] Every such array stores a length, which the compiler determines during compilation. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:24:27] If the variadic list is empty, or its element type has zero size, the compiler produces an empty array with a null pointer. [@jblow-stream-2021-03-22-making-gains, 1:08:14]

## Type checking

During type checking, each argument is assigned its position, and the arguments that belong to the variadic list are identified. [@jblow-stream-2019-09-04-compiler-pro-gramming-bwmv4sox3re, 1:24:14]

## Evaluation

An argument to a variadic call may contain branching, which takes effect during argument evaluation. [@jblow-stream-2021-03-22-making-gains, 0:43:00] Arguments of a variadic call may be calls, including nested ones. [@jblow-stream-2021-03-22-making-gains, 2:31:34]

```jai
result := f(g(1), g(2), g(3), g(f(4)));
```

## Spreading arrays

An array supplies the variadic arguments when the call uses `..` with that array. [@jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup, 0:42:00] Spreading applies only to the final parameter of a declaration, whatever order the call lists its arguments in. [@jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup, 0:47:31] With `..`, variadic arguments can also reach polymorphic structs and procedures. [@jblow-stream-2021-06-21-morning-bugsnax, 0:03:38]

## Polymorphic variadic procedures

A variadic element may keep a polymorphic type mark even after that type is resolved elsewhere. [@jblow-stream-2021-12-19-delivering-value-people-short-stream, 0:09:50]

## Restrictions

A procedure with a variadic parameter cannot return a variadic value. [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 3:31:21]
