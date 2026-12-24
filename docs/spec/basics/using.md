# using

The `using` keyword on declarations, parameters, struct members and imports.

## Statements

Inside a procedure body, `using` can begin a statement. The operand may be a struct instance, a global variable, or a dotted path such as `gamepad.left_stick`, and after the statement the operand's names can be written without the operand as a prefix. A `using` applied to an enum brings all of its members into scope, so each member can be referred to by its bare name.[1][2][3][4][5][6]

Within a function body, a `using` statement lets a value's members be written without the value's name. In the following procedure, the bare name `bar` is resolved through the parameter `foo`.[7]

```jai
foo_2 :: (foo: Foo) -> int {
    using foo;
    return bar;
}
```

## Declarations

### Forms

A `using` may come before a declaration or an identifier. In shorthand form, the keyword may be placed directly on a declaration, and the names that the declaration introduces become available through that shorthand. A `using` declaration is not evaluated as an expression. It emits no code and stays in effect through type inference.[8][9][10][11][12]

A `using` may also bind a name to the result of a cast. The line below binds `binop` to a cast of `root` to `*Code_Binary_Operator`.[13]

```jai
using binop := root.(*Code_Binary_Operator);
```

### Storage

A `using` may reference a struct whose members are all constants, and it works on an undeclared struct as long as that struct has constant members. A `using` may also reference a namespace that has global storage. Constant declarations can be made visible through `using` with no storage needed, whereas a `using` of a struct needs storage declared for each imported declaration that requires it. Names that a `using` on a struct inserts are unknown until that struct's type is available.[14][15][16][17][18][19]

## Struct members

A struct field may be declared with `using`. Inside a struct body, the text that follows `using` is read as a declaration, and a `using` member can include a base struct. The following struct includes `Slide_Item` through `using`.[7][20][21]

```jai
Slide_Text :: struct {
    using base: Slide_Item;
}
```

A struct member declared with `using` is anonymous, so the nested value can be reached without writing the member's name. The members of a used struct are then available through the containing struct, and its names are placed at the outermost level of that struct. A member may be written in the shortened form or with its full path. A named field marked `#as using` becomes visible through the interface of the enclosing type.[22][23][24][25][26][27]

A struct body can contain several `using` members, so one struct can use several interface structs. A `using` inside a struct can refer to a substruct or to a function. A struct defines a namespace, and `using` can bring its member variables into another struct's body.[28][29][30]

A `using` of a module in a struct body brings the module's names into that body, for member defaults, constants and member procedures. It adds no members to the struct, so `S.name` does not reach them.

```jai
Circle :: struct {
    using Math;

    radius := sqrt(16.0);
}
```

If a function parameter has the type of a struct member marked `using`, the containing struct can be passed as the argument for that parameter. A pointer to the containing struct can be passed for a pointer to the member, and it then points at the member. Two `using` members of the same type make the conversion an error. A `using` expression used by value produces a local copy on the stack.[31][32]

## Parameters

A parameter of a procedure may carry the `using` keyword ahead of its name, as in `using config: *Level_Config`, and its type may be a pointer. The fields of such a parameter are accessible inside the procedure without qualification by the parameter name. A `using` parameter can appear alongside ordinary parameters. The following procedure returns a field of its `using` parameter without the parameter name.[33][34][35][36][7]

```jai
foo_1 :: (using foo: Foo) -> int {
    return bar;
}
```

## Enum bodies

An enum body may begin a line with `using` and the name of another enum, as in `using Scancode;`. The other enum's names are then reachable through this enum with the values they have there. They do not become members of this enum, so they add nothing to its member list and do not shift the values of the members written after them. The `,only(...)` and `,except(...)` modifiers choose which names come in, and constants declared in the body can refer to the names that came in.[37][38]

```jai
Key :: enum u32 {
    using,except(COUNT) Scancode;
    MOUSE;
    COUNT;
}
```

## Imports

A `using` declaration on a named import can carry the `,only` and `,except` modifiers. `,only` restricts the import to the listed names, and `,except` keeps the listed names from being used automatically while other names remain usable. Each kind of modifier can appear only once on one `using` declaration. The following declaration selects only `getenv` from the `POSIX` module.[39][40][41]

```jai
using,only(getenv) POSIX :: #import "POSIX";
```

The `,only` and `,except` modifiers may be combined on one declaration. The `using,map(mapper)` modifier passes each imported name to `mapper`, a procedure of type `([] string) -> ()`. The mapper can replace a name with another name, or return an empty string to reject it.[41][42][43]

## Name lookup and scope

The names that a `using` brings in are placed in the scope that contains that `using`. A `using` on a module struct places its names into the enclosing scope. A lookup performed in that scope can resolve to the imported name rather than to a struct member that would otherwise need an instance.[44][45][46]

A `using` pulls names through namespaces. A `using` can also bring members from a value that is two levels deep into the current scope. Declarations imported by `using` in separate scopes may shadow each other and do not count as a double declaration.[47][48][49][50]

## Errors

Inside an enum body, `using` takes only the name of another enum, so a member declaration such as `using pt: Pt;` is an error. An expression that cannot take a `using` prefix causes the compiler to emit an error when `using` precedes it. A `using` statement that imports a field whose name is already declared is an error. A `using` applied to a context outside an imperative scope is an error.[51][52][53]

When multiple `using` declarations bring fields sharing one name, or conflicting names, into one scope, the compiler reports an error and rejects the program. Two enums named by `using` that each have a member of one name conflict in the same way. A struct's own member hides a member of that name that a `using` member brings in. At file scope, the compiler expects a declaration to follow `using`, so a bare `using` cannot appear there.[54][55][56]

[1]: @jblow-stream-2025-03-29-buying-melania-coin 1:15:35
[2]: @jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand 1:30:21
[3]: @cakez-2024-01-05-i-made-terraria-jai-programming-language 0:11:20
[4]: @tsoding-daily-2024-07-16-coding-army-bots 0:51:32
[5]: @jblow-2018-02-05-super-stream-sunday-q-compiler-debugging 0:24:30
[6]: @jblow-stream-2020-01-08-morning-movement-debugging 0:19:20
[7]: @reddit-2024-05-13-as-i-understand-it-keyword-using-l3tgvw9
[8]: @jblow-stream-2019-01-29-night-time-compiler-improvement-stream 2:12:18
[9]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 2:50:45
[10]: @jblow-stream-2019-01-29-night-time-compiler-improvement-stream 2:12:35
[11]: @jblow-2014-11-12-namespaces-using-part-1 1:35:03
[12]: @jblow-2014-11-12-namespaces-using-part-1 1:21:04
[13]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 1:01:31
[14]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 0:20:13
[15]: @jblow-2018-02-05-super-stream-sunday-q-compiler-debugging 0:52:21
[16]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 0:19:19
[17]: @jblow-stream-2019-01-29-compiler-debugging-simplification-involving 1:34:00
[18]: @jblow-stream-2019-01-29-super-stream-sunday-compiler-debugging-1 0:37:50
[19]: @jblow-stream-2019-01-29-compiler-bug-fixin-5b0q3yi2jzy 1:14:41
[20]: @jblow-2015-01-21-q-after-data-oriented-demo 0:41:02
[21]: @jblow-2017-08-04-slideshow-program-part-2-input-handling 0:03:00
[22]: @jblow-stream-2019-09-04-working-that-compiler-stuff-3 2:00:03
[23]: @jblow-2015-01-21-data-oriented-demo-soa-composition 0:33:14
[24]: @jblow-stream-2019-01-29-compiler-programming-trying-ask-where-visual 1:31:57
[25]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 2:44:30
[26]: @jblow-stream-2026-06-25-delivering-value-people 1:54:17
[27]: @reddit-2025-10-25-jai-mr-blow-style-modeling-entities-nlcwjkd
[28]: @jblow-2015-01-21-q-after-data-oriented-demo 0:24:27
[29]: @jblow-stream-2019-09-04-compiler-factor-name-link-apart-from 0:49:50
[30]: @steven-mccauley-2026-11-23-learning-jai-programming-episode-6 1:11:52
[31]: @jblow-2015-01-21-data-oriented-demo-soa-composition 0:33:31
[32]: @jblow-2017-07-20-animation-control-1 2:17:10
[33]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 2:55:38
[34]: @reddit-2026-05-25-whats-deal-jai-onsl591
[35]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:35:51
[36]: @jblow-stream-2021-05-04-editing-text-files-3 0:25:04
[37]: @fda0/treasure src/game/game_key.jai:7
[38]: @electro593/just-an-idea server/src/modules/Sqlite.jai:38
[39]: @jblow-stream-2025-03-19-macrodata-refinement 0:54:10
[40]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 1:53:27
[41]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 2:05:05
[42]: @jblow-stream-2022-11-01-delivering-value-people 0:50:34
[43]: @jblow-stream-2022-11-01-delivering-value-people 0:07:15
[44]: @jblow-stream-2024-11-06-compiler-q-september-2024 1:59:20
[45]: @jblow-2018-05-27-serious-lambda-refactor-part-2 0:10:08
[46]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 3:32:02
[47]: @jblow-stream-2019-10-01-dank-compiler-improvement-memes 1:53:02
[48]: @accu-conference-2019-04-18-jai-programming-language-what-can-we 0:06:46
[49]: @jblow-2017-02-06-game-engine-programming-drop-down-console 0:11:14
[50]: @jblow-2017-08-05-slideshow-program-part-3-font-properties 0:28:29
[51]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings 0:14:02
[52]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og 1:43:28
[53]: @jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i 0:48:13
[54]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings 2:25:22
[55]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:15:05
[56]: @jblow-2017-02-06-game-engine-programming-drop-down-console 0:12:45
