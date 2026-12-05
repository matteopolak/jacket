# Type inference

How the compiler infers the type of a declaration or expression.

## Declarations

### Inferred types

When a declaration specifies no type, the type of the declared name is inferred. [@valigo-2026-06-16-power-simplicity-jai, 0:15:49] The compiler can meet a declaration with an inferred type that has no value set. [@jblow-stream-2020-07-23-compiler-pro-gramming-code-deletion-party, 2:32:15]

### Constants

A constant declared with `::` and an integer value has an inferred integer type, as in the following declaration. [@reddit-2020-05-01-jai-faq-gbp7bv]

```jai
foo :: 5      // is a constant inferred as an integer
```

### Variables

A variable declared with `:=` and an integer value has an inferred integer type, as in the following declaration. [@reddit-2020-05-01-jai-faq-gbp7bv]

```jai
foo := 5      // is inferred as an integer
```

## Numeric constants

Integer values with no other type constraint are eventually converted to the default integer type, a signed 64-bit integer. [@jblow-2015-08-05-demo-bounds-check-here-strings-overloading, 1:21:32] A numeric constant passed as a call argument takes the type that the argument expects. [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 2:19:41]

## Direction of inference

Inference proceeds one way only, moving from the leaves of a syntax tree up toward the root. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 88] A value on a separate branch of the tree, such as `mask`, does not cause the expression `1 << bit` to be cast. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 96] Downward inference is applied to struct array literals and is not applied to binary OR expressions. [@jblow-stream-2023-02-18-compiler-q-people, 2:48:38]

## Procedures

A procedure's return type is not inferred from its body. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 2:03:33] Inference for procedures is driven by procedure substitution, and it does not run in every direction. [@jblow-stream-2019-01-29-robustness-weird-polymorphism-cases, 0:48:21] A call to a generated procedure is emitted only after inference has run on that procedure. [@jblow-stream-2021-03-21-morning-compiler-programming, 0:46:23] During the type inference phase, the compiler type-checks code, triggers specialization of polymorphic functions, and resolves overloads. [@jblow-2017-02-04-livestream-compiler-debugging, 0:01:07]

## Dependencies

If an expression's type relies on a name whose resolution is incomplete, inference pauses and continues after that name is resolved. [@jblow-2017-01-22-pre-stream-q-before-demo-renamers, 0:11:58] Dependencies can form cycles that the compiler encounters during inference. [@jblow-2014-11-22-working-dependency-stuff, 0:33:04]

## Errors

If the type of a declaration cannot be inferred, the compiler reports an error. [@jblow-stream-2020-01-08-programming-compiler-stuff, 1:34:30]
