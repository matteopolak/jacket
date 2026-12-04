# using

The `using` keyword on declarations, parameters, struct members and imports.

Using a struct member with `using` exposes the contained value’s fields through the containing struct. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 1:17:01]

```jai
Bar :: struct {
   using foo: Foo;
}
```

A `using` statement in a function scope makes the value’s fields available without the value’s name. [@reddit-2024-05-13-as-i-understand-it-keyword-using-l3tgvw9]

```jai
foo_2 :: (foo: Foo) -> int {
    using foo;
    return bar;
}
```

A `using` parameter makes the parameter’s fields directly accessible inside the procedure. [@reddit-2026-05-25-whats-deal-jai-onsl591]

A `using` declaration inserts names into the current scope, where name lookup can find them. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:10:08]

Declaration-style `using` applies to structs and enum pointers. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 1:12:24]

Using a struct field can make the containing value usable where the field’s type is expected. [@reddit-2020-05-08-compiler-lets-documenting-fpwit8r]

If multiple `using` declarations introduce fields with the same name, the compiler reports an error. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 2:25:22]
