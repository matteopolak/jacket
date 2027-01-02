# #modify

The `#modify` directive on procedures and structs.

## Placement and evaluation

A `#modify` block sits between the header of a procedure or struct and its body. Whenever the compiler type checks a call to the function, the block runs at compile time as bytecode, with the type of the value under inspection passed in. The block is shared by all polymorphs of a function and is not re-polymorphed on each polymorph. The directive also takes effect when a type block expression is evaluated.[1][2][3][4][5]

## Return values

A modify block must return `true` or `false`. Returning `true` accepts the polymorph, and returning `false` rejects it. The block can also return an error message, which is reported when compilation of the function fails. This `#modify` block returns `true` unconditionally.[6][7][8][1]

```jai
proc :: (a: $T)
#modify {
    return true;
}
{
}
```

## Modify procedures

Whatever a modify directive names must be a procedure. For a modify procedure, the compiler determines each parameter's meaning from its name: `#modify name` calls `name`, passing each parameter the polymorph variable of the same name, or its address for a pointer parameter. `#modify check(T)` of a `bool` procedure rejects the polymorph when it returns `false`. When the caller leaves a polymorphic variable unspecified, a modify procedure can supply a default type for it. The compiler holds off on reporting a missing type declaration until it has checked whether a modify procedure supplies one.[9][10][11][12]

## Polymorph variables

A modify block changes the value of a polymorph variable by assigning to it, and the rest of the call uses the new value. This also changes the types of the procedure's parameters that use the variable. Only polymorph variables can be changed.[13][1][14][15][16]

```jai
widen :: (a: $T) #modify { T = s64; return true; } {
}
```

`#dynamic_specialize` before a polymorphic struct's name and arguments gives the instance of the struct for values that the block computes, so a block can choose a procedure's return type.[17][18]

```jai
make :: ($T: Type) -> $R
#modify {
    R = #dynamic_specialize Box(T = T);
    return true;
} {
    result: R;
    return result;
}
```

## Structs

The directive can also be applied to structs. In a polymorphic struct, the modify block is plain code whose `true` or `false` result admits or refuses the polymorph. The block runs before the struct exists, so it cannot inspect the struct it is deciding about.[19][20][21][22]

A struct that `#add_context` names through a pointer, as in `#add_context buffer: *Buffer(Action);`, needs only the instance to exist during the layout of `Context`, so its `#modify` block runs once `Context` is complete. The block can reject the arguments or accept them as written; a block that changes them is an error there.

## Constraints

A modify block constrains a polymorphic procedure or struct by inspecting its type parameters and deciding whether the constraints hold. Several modify checks may be chained, and they run in sequence.[23][24][25]

[1]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 1:40:03
[2]: @tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments 1:06:03
[3]: @jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3 2:53:53
[4]: @jblow-stream-2025-03-19-macrodata-refinement 2:07:26
[5]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 2:47:59
[6]: @tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments 1:05:58
[7]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 3:27:17
[8]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:28:46
[9]: @jblow-2015-04-02-polymorphic-procedures-part-2 0:30:53
[10]: @jblow-2015-04-02-polymorphic-procedures-part-2 0:38:56
[11]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:43:21
[12]: @jblow-2018-02-09-better-procedure-calls-1 0:43:38
[13]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 1:30:00
[14]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:07:54
[15]: @tsoding-daily-2022-06-22-migrating-from-zig-jai 0:49:13
[16]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 0:28:12
[17]: @nemoinfo/tensor .old/tensor.jai:49
[18]: @gufnz/jaimodules-units module.jai:764
[19]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:29:28
[20]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 2:23:08
[21]: @jblow-2018-01-11-constant-modify-structs 1:31:06
[22]: @jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1 2:09:19
[23]: @judah-2024-04-22-jai-w-judah-003-modify 0:09:57
[24]: @jblow-stream-2023-03-29-programming-language-q 1:02:46
[25]: @judah-2024-04-22-jai-w-judah-003-modify 0:06:38
