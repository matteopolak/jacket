# #modify

The `#modify` directive on procedures and structs.

## Placement

A `#modify` block sits between the header of a procedure or struct and its body. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:40:03] [@tsoding-daily-2022-06-22-migrating-from-zig-jai, 0:49:13]

A `#modify` directive may also be attached to a struct. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:29:28]

A `#modify` directive attached to a procedure is copied along with that procedure. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by, 2:56:10]

## Parameters

The compiler determines what each parameter of a `#modify` procedure means from that parameter's name. [@jblow-2015-04-02-polymorphic-procedures-part-2, 0:38:56]

For a struct, the parameters of its `#modify` block are types, while for a lambda they are type infos. [@jblow-2018-01-11-constant-modify-structs, 1:31:06]

## Execution

Whenever a call to a function undergoes type checking, its `#modify` block runs at compile time and receives the type under inspection. [@tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments, 1:06:03]

The `#modify` block of a function is executed as that function is compiled. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:28:46]

Several `#modify` checks can be chained, and they run in sequence. [@judah-2024-04-22-jai-w-judah-003-modify, 0:06:38]

Evaluating a type block expression causes the compiler to run `#modify` directives. [@jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking, 2:47:59]

## Results

A `#modify` block must yield `true` or `false`, where `true` accepts the polymorph and `false` rejects it. [@tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments, 1:05:58] [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:23:08] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:27:17]

## Procedures

A `#modify` procedure is a bytecode procedure that runs at compile time. [@jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3, 2:53:53]

A `#modify` procedure receives the previous expressions as values and can alter them, including polymorph arguments. [@jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3, 2:50:14] [@jblow-stream-2019-09-04-learning-design-patterns-webscale-big-data, 5:54:30]

## Polymorph variables

A `#modify` block can change the values of polymorph variables, reject a polymorph, or supply a polymorph for a set of combined variables. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:40:03] [@tsoding-daily-2022-06-22-migrating-from-zig-jai, 0:49:13]

Once a `#modify` block changes a polymorph variable, the remainder of the call uses the changed value. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:40:03]

A `#modify` directive can modify a polymorph constant but cannot modify a value that is not polymorphic. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 0:28:12]

A polymorph variable can be changed by copying its declaration into the constants block. [@jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4, 1:30:00]

A polymorphic procedure's input variables can have their types altered by a `#modify` block. [@jblow-2019-10-31-livestream-metaprogramming-use-case-command-line, 1:07:54]

When a call leaves a polymorphic variable unspecified, a `#modify` procedure can give it a fallback type. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:46:48]

A polymorphic procedure can have compile-time code attached through this directive, and that code converts user-supplied types into the types of the function it generates. [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:43:21]

## Constraints

Type parameters of polymorphic procedures and structs can be validated by a `#modify` block, which reports whether validation passes. [@judah-2024-04-22-jai-w-judah-003-modify, 0:09:57]

Overload resolution can exclude array types through a `#modify` directive. [@jblow-stream-2023-03-29-programming-language-q, 1:02:46]

A `#modify` block can restrict the argument types that a polymorphic procedure accepts. [@reddit-2025-01-17-how-polymorphism-done-jai-m7l1h8k]

```jai
bar :: (a: $T) -> #modify {
        return T == int || T == float; // returning true means that i's valid.
    } {
        // ...
    }
```

## Limitations

A `#modify` block stays the same across a function's polymorphs and is not instantiated again for each one. [@jblow-stream-2025-03-19-macrodata-refinement, 2:07:26]

Because a struct does not yet exist when a `#modify` block executes, that block cannot use the struct as a constructor while altering the procedure. [@jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1, 2:09:19]

The directive is intended to change lambda bake arguments, though this may not yet work because `#modify` runs before bake. [@jblow-stream-2019-01-29-compiler-programming-5, 1:40:36]

## Errors

The Boolean result of a function's `#modify` block decides whether that function may be compiled, and an error message is reported when compilation fails. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:28:46]
