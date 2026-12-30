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

A `using` may come before a declaration or a name. Placed on a declaration, it makes the names of what is declared available directly. `using` is not an expression: it produces no code and takes effect during type checking.[8][9][10][11][12]

A `using` can also sit on a declaration whose value is a cast. The line below declares `binop` and makes the members of the node it points at available.[13]

```jai
using binop := root.(*Code_Binary_Operator);
```

### Storage

A `using` of a struct type brings in its constants, which need no instance. Its other members need an instance, such as a variable or a parameter. The names a `using` adds are not known until the struct's type has been resolved.[14][15][16][17][18][19]

## Struct members

A struct field may be declared with `using`. Inside a struct body, the text that follows `using` is read as a declaration, and a `using` member can include a base struct. The following struct includes `Slide_Item` through `using`.[7][20][21]

```jai
Slide_Text :: struct {
    using base: Slide_Item;
}
```

The members of a `using` member can be reached directly through the containing struct, or through the member's name.[22][23][24][25][26][27]

A struct body can contain several `using` members, so one struct can take in several others.[28][29][30]

A `using` of a module in a struct body brings the module's names into that body, for member defaults, constants and member procedures. It adds no members to the struct, so `S.name` does not reach them.

```jai
Math :: #import "Math";

Circle :: struct {
    using Math;

    radius := sqrt(16.0);
}
```

A `using` member only brings its names in. For the struct to convert to the member's type, by value or through a pointer, the member needs [`#as`](../compile-time/directives.md#overlays-and-as-members) too, on either side of `using`.[31][32][33] A converted pointer points at the member. Two `#as` members of the same type make the conversion an error. Passing by value copies the member.[34]

## Parameters

A parameter of a procedure may carry the `using` keyword ahead of its name, as in `using config: *Level_Config`, and its type may be a pointer. The fields of such a parameter are accessible inside the procedure without qualification by the parameter name. A `using` parameter can appear alongside ordinary parameters. The following procedure returns a field of its `using` parameter without the parameter name.[35][36][37][38][7]

```jai
foo_1 :: (using foo: Foo) -> int {
    return bar;
}
```

## Enum bodies

An enum body may begin a line with `using` and the name of another enum, as in `using Scancode;`. The other enum's names are then reachable through this enum with the values they have there. They do not become members of this enum, so they add nothing to its member list and do not shift the values of the members written after them. The `,only(...)` and `,except(...)` modifiers choose which names come in, and constants declared in the body can refer to the names that came in.[39][40]

```jai
Key :: enum u32 {
    using,except(COUNT) Scancode;
    MOUSE;
    COUNT;
}
```

## Imports

A `using` declaration on a named import can carry the `,only` and `,except` modifiers. `,only` restricts the import to the listed names, and `,except` keeps the listed names from being used automatically while other names remain usable. Each kind of modifier can appear only once on one `using` declaration. The following declaration selects only `getenv` from the `POSIX` module.[41][42][43]

```jai
using,only(getenv) POSIX :: #import "POSIX";
```

The `,only` and `,except` modifiers may be combined on one declaration. The `using,map(mapper)` modifier passes each imported name to `mapper`, a procedure of type `([] string) -> ()`. The mapper can replace a name with another name, or return an empty string to reject it.[43][44][45]

## Name lookup and scope

The names a `using` brings in are placed in the scope that contains the `using`. Lookup in that scope finds them like other names.[46][47][48]

A `using` can reach through namespaces and can name a member two levels deep, such as `gamepad.left_stick`. `using` statements in separate nested scopes may shadow each other without counting as a redeclaration.[49][50][51][52]

## Errors

Inside an enum body, `using` takes only the name of another enum, so a member declaration such as `using pt: Pt;` is an error. A `using` on a value that has no members is an error. So is a `using` that brings in a name that is already declared.[53][54][55]

When two `using` declarations bring the same name into one scope, the compiler reports an error. Two enums named by `using` that each have a member of one name conflict in the same way. A struct's own member hides a member of that name that a `using` member brings in. At file scope, `using` must be followed by a declaration or a name.[56][57][58]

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
[31]: @jblow-stream-2025-03-28-late-night-overhead-map-club 1:19:38
[32]: @reddit-2025-01-17-how-polymorphism-done-jai-m7l1h8k
[33]: @valigo-2026-06-16-power-simplicity-jai 0:32:43
[34]: @jblow-2017-07-20-animation-control-1 2:17:10
[35]: @jblow-stream-2023-07-06-blowing-off-steam-by-working-stupid-yejcsohslr0 2:55:38
[36]: @reddit-2026-05-25-whats-deal-jai-onsl591
[37]: @jblow-2015-04-01-polymorphic-procedures-part-1 0:35:51
[38]: @jblow-stream-2021-05-04-editing-text-files-3 0:25:04
[39]: @fda0/treasure src/game/game_key.jai:7
[40]: @electro593/just-an-idea server/src/modules/Sqlite.jai:38
[41]: @jblow-stream-2025-03-19-macrodata-refinement 0:54:10
[42]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 1:53:27
[43]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 2:05:05
[44]: @jblow-stream-2022-11-01-delivering-value-people 0:50:34
[45]: @jblow-stream-2022-11-01-delivering-value-people 0:07:15
[46]: @jblow-stream-2024-11-06-compiler-q-september-2024 1:59:20
[47]: @jblow-2018-05-27-serious-lambda-refactor-part-2 0:10:08
[48]: @jblow-stream-2019-01-29-compiler-work-using-improvements-fc8hxrfms2i 3:32:02
[49]: @jblow-stream-2019-10-01-dank-compiler-improvement-memes 1:53:02
[50]: @accu-conference-2019-04-18-jai-programming-language-what-can-we 0:06:46
[51]: @jblow-2017-02-06-game-engine-programming-drop-down-console 0:11:14
[52]: @jblow-2017-08-05-slideshow-program-part-3-font-properties 0:28:29
[53]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings 0:14:02
[54]: @jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og 1:43:28
[55]: @jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i 0:48:13
[56]: @jblow-stream-2019-09-04-compiler-cleanups-restructurings 2:25:22
[57]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 0:15:05
[58]: @jblow-2017-02-06-game-engine-programming-drop-down-console 0:12:45
