# using

The `using` keyword on declarations, parameters, struct members and imports.

## Forms of `using`

`using` can precede a declaration or an identifier. [@jblow-stream-2019-01-29-night-time-compiler-improvement-stream, 2:12:18]

A `using` statement is accepted inside a procedure. [@jblow-stream-2025-03-29-buying-melania-coin, 1:15:35]

A `using` can introduce a name bound to a cast expression. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 1:01:31]

```jai
using binop := root.(*Code_Binary_Operator);
```

The `using` keyword may be attached to a declaration itself as shorthand. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:50:45]

A `using` declaration names a type, and the members of that type can be used without the type as a qualifier. [@jblow-stream-2026-06-25-delivering-value-people, 1:16:15]

A `using` statement can bring the members of a value nested two levels deep into the current scope. [@jblow-2017-02-06-game-engine-programming-drop-down-console-dtu8jtguq3y, 0:11:14] [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 1:30:21]

```jai
using gamepad.left_stick;
```

### Placement

At file scope, `using` must be followed by a declaration. [@jblow-2017-02-06-game-engine-programming-drop-down-console-dtu8jtguq3y, 0:12:45]

The operand of `using` is limited to structs and enums. [@jblow-stream-2021-07-16-final-miami-bugsnax-now, 0:22:00]

An enum body cannot contain a `using` declaration. [@jblow-stream-2020-12-04-compiler-bug-reduction-production, 0:34:14]

## Scope and lookup

The names that a `using` introduces belong to the scope that contains that `using`. [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:59:20]

A lookup in that scope can resolve to an imported name rather than to a struct member that would need an instance. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 0:10:08]

A `using` is a declaration that produces no code of its own and takes part in identifier lookup and type inference. [@jblow-2014-11-12-namespaces-using-part-1, 1:21:04] [@jblow-2014-11-12-namespaces-using-part-1, 1:26:34]

Expression evaluation does not apply to a `using` declaration. [@jblow-2014-11-12-namespaces-using-part-1, 1:35:03]

A `using` may refer to an identifier that has not been loaded yet, and it is handled once that identifier is loaded. [@jblow-2014-11-12-namespaces-using-part-1, 1:29:47]

A declaration that has no identifier needs an explicit `declaration no identifier` flag. [@jblow-2014-11-12-namespaces-using-part-1, 1:33:37]

Before an imported declaration is added to the enclosing scope, the compiler checks for redeclaration. [@jblow-2014-11-12-namespaces-using-part-2, 0:08:30]

While a `using` in a scope is pending, that scope cannot be used for variable lookup, because further declarations may still arrive there. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 2:28:01]

The names a `using` inserts from a struct are unknown until the struct's type is resolved. [@jblow-stream-2019-01-29-compiler-bug-fixin-5b0q3yi2jzy, 1:14:41]

### Storage and constants

A `using` can import a constant that has no storage. [@jblow-stream-2019-01-29-compiler-debugging-simplification-involving, 1:34:00]

A `using` of a struct whose imported declarations need storage requires that storage to be declared. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 0:37:50]

`using` accepts an undeclared struct when its members are constant. [@jblow-2018-02-05-super-stream-sunday-q-compiler-debugging, 0:52:21]

A `using` may name a namespace that has global storage. [@jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1, 0:19:19]

## Struct members

A struct field marked with `using` makes the fields of its type available directly on the containing struct. [@reddit-2025-10-25-jai-mr-blow-style-modeling-entities-nlcwjkd] [@reddit-2024-05-13-as-i-understand-it-keyword-using-l3tgvw9] [@jblow-stream-2019-09-04-working-that-compiler-stuff-3, 2:00:03]

```jai
Bar :: struct {
   using foo: Foo;
}
```

A field marked `#as using` makes the members of its type reachable from the containing struct, and it is visible through the outer type's interface. [@jblow-stream-2026-06-25-delivering-value-people, 1:54:17] [@reddit-2025-01-17-how-polymorphism-done-jai-m7l1h8k]

```jai
#as using entity: Entity;
```

Because a `using` member is anonymous, the members of the nested value can be accessed without the member's name. [@jblow-2015-01-21-data-oriented-demo-soa-composition, 0:33:14]

A `using` member of a struct may be a nested struct or a procedure. [@jblow-stream-2019-09-04-compiler-factor-name-link-apart-from, 0:49:50]

A struct can have several `using` members. [@jblow-2015-01-21-q-after-data-oriented-demo, 0:24:27]

In a struct body, the text that follows `using` is read as a declaration. [@jblow-2015-01-21-q-after-data-oriented-demo, 0:41:02]

Inside a struct, `using` lifts the names of the used struct to the outer struct's top level. [@jblow-stream-2019-01-29-compiler-programming-trying-ask-where-visual, 1:31:57]

A `using` applied to a struct or module struct places its names into the scope where the `using` appears. [@accu-conference-2019-04-18-jai-programming-language-what-can-we, 0:06:46] [@jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i, 3:32:02]

A struct is a namespace, and `using` can bring its member variables into another struct's scope. [@steven-mccauley-2026-11-23-learning-jai-programming-episode-6, 1:11:52]

A struct can use members that come from another scope through `using`. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 3:00:14]

`using` can expose a struct's procedures so they are callable without qualifying them by that struct. [@tsoding-daily-2025-01-18-jai-situation-insane, 0:17:05]

With `using` on a struct, its members can be referenced in shortened form without explicit dereferencing, or through explicit references. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:44:30] [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:31:41]

A value of the containing struct is accepted where the type of a `using` field is expected. [@reddit-2020-05-08-compiler-lets-documenting-fpwit8r] [@jblow-2015-01-21-data-oriented-demo-soa-composition, 0:33:31]

## Procedure parameters

A procedure can mark a parameter with `using`. [@reddit-2024-05-13-as-i-understand-it-keyword-using-l3tgvw9]

```jai
foo_1 :: (using foo: Foo) -> int {
    return bar;
}
```

A parameter marked `using` makes its fields directly accessible in the procedure, without the parameter name as a qualifier. [@reddit-2026-05-25-whats-deal-jai-onsl591] [@jblow-2015-04-01-polymorphic-procedures-part-1, 0:35:51]

Inside a procedure body, `using` on a value lets its fields be referenced without the value's name. [@reddit-2024-05-13-as-i-understand-it-keyword-using-l3tgvw9]

Names from `using` enter a procedure body but never its header. [@jblow-2018-05-27-serious-lambda-refactor-part-2, 3:12:14]

## Enums

Applying `using` to an enum makes each member writable without the enum name. [@episode-7-unions-2026-11-24-learning-jai-programming, 0:38:30] [@jblow-2018-02-05-super-stream-sunday-q-compiler-debugging, 0:24:30]

A `using` statement can import the members of a nested enum type. [@jblow-stream-2020-01-08-morning-movement-debugging, 0:19:20]

```jai
using Undo_Action.Action_Type;
```

## Import modifiers

The modifier `using,only` on a named import can pick one imported name. [@jblow-stream-2025-03-19-macrodata-refinement, 0:54:10]

```jai
using,only(getenv) POSIX :: #import "POSIX";
```

The `,except` modifier on a named import keeps the listed name from automatic use. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 1:53:27]

```jai
using,except(Node) Trees :: #import, file "trees.jai";
```

A `using` declaration takes at most one modifier of each kind. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:05:05]

`,only` and `,except` can be applied together to one `using` declaration. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:05:05]

```jai
using,only (x, y, length),except(y) v;
```

The `using,map(mapper)` modifier passes imported names to `mapper`, a procedure of type `([] string) -> ()`. [@jblow-stream-2022-11-01-delivering-value-people, 0:07:15] [@jblow-stream-2022-11-01-delivering-value-people, 0:50:34]

The mapper receives each name and either returns a replacement name or returns an empty string, which rejects the name. [@jblow-stream-2022-11-01-delivering-value-people, 0:50:34]

## Errors

A `using` placed before an expression that cannot accept it is a compile error. [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 0:14:02]

Bringing a context into scope with `using` inside a non-imperative scope is an error. [@jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i, 0:48:13]

Several `using` declarations that bring conflicting names into one scope produce an error. [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 0:15:05] [@jblow-stream-2019-09-04-compiler-cleanups-restructurings, 2:25:22]

A `using` statement that imports a field whose name is already declared is reported as a redeclaration error. [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 1:43:28]
