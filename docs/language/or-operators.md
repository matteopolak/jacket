# or_else and or_return

The `or_else` and `or_return` macros for handling failure values.

## or_else

### Form and evaluation

The `or_else` behaviour is implemented as a macro in user code. Its argument must be a procedure call, and giving any other expression is reported as an error. The argument is taken as code, and it is not evaluated at the call site. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:18:55] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:56:09] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:57:00]

### Behaviour

The macro reads the second return value of the call, and when that value is false it yields the default result. The macro can turn a procedure call into code that returns early from the target procedure. [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:54] [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:22:22]

### Type checking

The macro keeps type checking intact, so an argument of the wrong expected type is a compile error. The example below checks that the call's second return value is a `bool` and takes `T` from the type of the first. [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:20:43] [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:47:19]

```
if second_return_type != bool {
return false, tprint("Expected second return type to be bool, but it was %", second_return_type);
}
T = first_return_type;
```

## or_return

### Definition and argument

`or_return` is a metaprogram that wraps procedure calls and processes the values they return. `or_return` accepts procedure calls as its argument, and applying `or_return` to an expression that is not a call is a compile error, as the line below shows. [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:01:12] [@valigo-2025-01-17-releasing-else-return-macros-today, 3:43:44] [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:19:01] [@valigo-2025-01-17-releasing-else-return-macros-today, 2:58:20]

```
or return foo
```

### Behaviour and result

When the last return value of the wrapped call evaluates to false, the macro returns from the surrounding procedure. The result of `or_return` can be assigned to a variable, as the line below shows with `destination`. [@valigo-2025-01-17-releasing-else-return-macros-today, 3:39:54] [@valigo-2025-01-17-releasing-else-return-macros-today, 1:10:17] [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 0:16:30]

```
destination = or_return of this
```

### Return values

The surrounding procedure may have named or unnamed return values, with no restriction between the two. The macro can check whether each return value of the surrounding procedure has a name. `or_return` supports up to ten return values. [@valigo-2025-01-17-releasing-else-return-macros-today, 3:37:37] [@valigo-2025-01-17-releasing-else-return-macros-today, 1:13:21] [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:07:38]

### Expansion

At runtime only the expansion of the macro is present; the macro itself is not. The expansion is checked for syntax and fully type-checked. [@valigo-2025-01-17-releasing-else-return-macros-today, 1:11:29] [@valigo-2025-01-17-releasing-else-return-macros-today, 1:14:34]

### Restrictions

A procedure that returns `void` cannot contain `or_return`, and doing so is a compile error. The meta program behind `or_return` must be executed in the build file. [@valigo-2025-01-17-releasing-else-return-macros-today, 2:01:49] [@valigo-2025-01-17-releasing-else-return-macros-today, 4:14:44]
