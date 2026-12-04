# Operators and expressions

Operators, operator overloading and the conditional expression `ifx`.

## Assignment

Jai supports `:=` for assignment. [@jblow-talks-3, 1:50:47]

```jai
new_fill_weight := fill_weight_total + child.size;
```

## Binary operators

Binary operators use peer-to-peer type checking, so a literal such as `1` can be checked against `mask` in `mask = 1`. [@reddit-107, 98]

## Shifts and rotates

Jai’s shift operators `«` and `»` have defined results when the shift amount is the word size or larger. [@stream-archives-1, 2:36:41]

The `»` operator accepts the `,logical` modifier to perform a logical right shift, including on signed types. [@stream-archives-1, 2:36:41]

The `«` operator accepts the `,small` modifier, which is unnecessary when the shift amount is constant. [@stream-archives-1, 0:26:11]

Jai supports `<<<` and `>>>` as bitwise integer rotate operators. [@stream-archives-1, 1:10:23]

## Operator overloading

Jai supports operator overloading for structs. [@stream-archives-91, 2:47:18]

Only a limited set of existing operators can be overloaded, and overloading does not affect the parser. [@stream-archives-51, 1:19:19]

An operator overload is declared with the operator name, a parameter list, and a return type. [@stream-archives-1, 1:15:27]

```jai
operator== :: (a1 : A, a2 : A) -> bool {
```

A symmetric operator overload can be called with its arguments in either order. [@stream-archives-51, 1:15:53]

## Expressions

Almost all Jai operators are left-associative, and Jai has no right-associative operators. [@reddit-109]
