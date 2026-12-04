# Operators and expressions

Operators, operator overloading and the conditional expression `ifx`.

## Assignment

Jai supports `:=` for assignment. [@jblow-2023-05-15-treemap-viewer-part-3, 1:50:47]

```jai
new_fill_weight := fill_weight_total + child.size;
```

## Binary operators

Binary operators use peer-to-peer type checking, so a literal such as `1` can be checked against `mask` in `mask = 1`. [@reddit-2023-02-10-transcript-december-2022-qa-10yion6-l1, 98]

## Shifts and rotates

Jai’s shift operators `«` and `»` have defined results when the shift amount is the word size or larger. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 2:36:41]

The `»` operator accepts the `,logical` modifier to perform a logical right shift, including on signed types. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 2:36:41]

The `«` operator accepts the `,small` modifier, which is unnecessary when the shift amount is constant. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 0:26:11]

Jai supports `<<<` and `>>>` as bitwise integer rotate operators. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:10:23]

## Operator overloading

Jai supports operator overloading for structs. [@jblow-stream-2019-01-29-compiler-bug-fixin, 2:47:18]

Only a limited set of existing operators can be overloaded, and overloading does not affect the parser. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 1:19:19]

An operator overload is declared with the operator name, a parameter list, and a return type. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 1:15:27]

```jai
operator== :: (a1 : A, a2 : A) -> bool {
```

A symmetric operator overload can be called with its arguments in either order. [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 1:15:53]

## Expressions

Almost all Jai operators are left-associative, and Jai has no right-associative operators. [@reddit-2024-01-27-leftassociative-exponentiation-1ac8mym]
