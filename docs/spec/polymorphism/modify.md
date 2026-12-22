# #modify

The `#modify` directive on procedures and structs.

## Placement and evaluation

A `#modify` block sits between the header of a procedure or struct and its body. Whenever the compiler type checks a call to the function, the block runs at compile time as bytecode, with the type of the value under inspection passed in. The block is shared by all polymorphs of a function and is not re-polymorphed on each polymorph. The directive also takes effect when a type block expression is evaluated. Modify directives do not accept usings.[1][2][3][4][5][6]

## Return values

A modify block must return `true` or `false`. Returning `true` accepts the polymorph, and returning `false` rejects it. The block can also return an error message, which is reported when compilation of the function fails. The example below shows a procedure whose modify block returns `true` unconditionally.[7][8][9][1]

```jai
proc :: (a : $T)
#modify
return true;
```

## Modify procedures

Whatever a modify directive names must be a procedure. For a modify procedure, the compiler determines each parameter's meaning from its name: `#modify name` calls `name`, passing each parameter the polymorph variable of the same name, or its address for a pointer parameter. `#modify check(T)` of a `bool` procedure rejects the polymorph when it returns `false`. The directive maps the types the caller supplies onto the types of the procedure it generates. When the caller leaves a polymorphic variable unspecified, a modify procedure can supply a default type for it. The compiler holds off on reporting a missing type declaration until it has checked whether a modify procedure supplies one.[10][11][12][13][14]

## Polymorph variables

A modify block can change the value of a polymorph variable by re-declaring it in a constants block. Once it has changed such a variable, the rest of the call uses the changed value. It can also change the types of a polymorphic procedure's input variables, and it can inject a polymorph tied to several variables considered together. Changes can target a constant but not a value that is not polymorphic. Each modify procedure receives the prior expressions as values and may alter them.[15][1][16][17][18][19]

## Structs

The directive can also be applied to structs. In a polymorphic struct, the modify block is plain code whose `true` or `false` result admits or refuses the polymorph. A struct's modify block receives types as its parameters, while a lambda's receives type infos. The block runs before the struct exists, so it cannot inspect the struct as its constructor.[20][21][22][23]

A struct that `#add_context` names through a pointer, as in `#add_context buffer: *Buffer(Action);`, needs only the instance to exist during the layout of `Context`, so its `#modify` block runs once `Context` is complete. The block can reject the arguments or accept them as written; a block that changes them is an error there.

## Constraints

A modify block constrains a polymorphic procedure or struct by inspecting its type parameters and deciding whether the constraints hold. Several modify checks may be chained, and they run in sequence.[24][25][26]

[1]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 1:40:03
[2]: @tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments 1:06:03
[3]: @jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3 2:53:53
[4]: @jblow-stream-2025-03-19-macrodata-refinement 2:07:26
[5]: @jblow-stream-2019-01-29-compiler-programming-tired-stream-just-looking 2:47:59
[6]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings-wmj36y8yuk 3:00:36
[7]: @tsoding-daily-2026-06-30-my-approach-parsing-command-line-arguments 1:05:58
[8]: @valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai 3:27:17
[9]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:28:46
[10]: @jblow-2015-04-02-polymorphic-procedures-part-2 0:30:53
[11]: @jblow-2015-04-02-polymorphic-procedures-part-2 0:38:56
[12]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:46:48
[13]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:43:21
[14]: @jblow-2018-02-09-better-procedure-calls-1 0:43:38
[15]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by-kuemxj1hb4 1:30:00
[16]: @jblow-2019-10-31-livestream-metaprogramming-use-case-command-line 1:07:54
[17]: @tsoding-daily-2022-06-22-migrating-from-zig-jai 0:49:13
[18]: @valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as 0:28:12
[19]: @jblow-2017-06-27-compiler-programming-polymorphism-cleanup-3 2:50:14
[20]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:29:28
[21]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 2:23:08
[22]: @jblow-2018-01-11-constant-modify-structs 1:31:06
[23]: @jblow-stream-2019-01-29-compiler-debugging-maybe-optimization-1 2:09:19
[24]: @judah-2024-04-22-jai-w-judah-003-modify 0:09:57
[25]: @jblow-stream-2023-03-29-programming-language-q 1:02:46
[26]: @judah-2024-04-22-jai-w-judah-003-modify 0:06:38
