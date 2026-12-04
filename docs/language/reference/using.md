# using

The `using` keyword on declarations, parameters, struct members and imports.

Using a struct member with `using` exposes the contained value’s fields through the containing struct. [@stream-archives-54, 1:17:01]

```jai
Bar :: struct {
   using foo: Foo;
}
```

A `using` statement in a function scope makes the value’s fields available without the value’s name. [@reddit-54]

```jai
foo_2 :: (foo: Foo) -> int {
    using foo;
    return bar;
}
```

A `using` parameter makes the parameter’s fields directly accessible inside the procedure. [@reddit-93]

A `using` declaration inserts names into the current scope, where name lookup can find them. [@jblow-streams-3, 0:10:08]

Declaration-style `using` applies to structs and enum pointers. [@stream-archives-54, 1:12:24]

Using a struct field can make the containing value usable where the field’s type is expected. [@reddit-7]

If multiple `using` declarations introduce fields with the same name, the compiler reports an error. [@stream-archives-54, 2:25:22]
