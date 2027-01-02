# Struct literals and initialization

Literals build struct and array values, and default values fill in what a declaration leaves out.

## Struct literals

### Forms

A struct literal that names its type has the form `Type.{...}`, where the braces hold the member values, and evaluating it produces a new struct value. A literal that starts with `.{` leaves the type to the context.[1][2][3] Here is a typed literal with positional values, one of them a cast.

```jai
KEYBDINPUT.{0, cast(u16)bind_scan, flags, 0, null}
```

When a declaration fixes the type, the braces need no leading dot, as in `v: Vector3 = {1, 2, 3};`. This also works on the right of an assignment, for a nested member and for the elements of an array literal.[4]

### Fields

A struct literal may omit the member names, and its values then go to the members in order. A member can also be named, as in `.{y = 2, x = 1}`, and named members can appear in any order, but a value without a name after a named one is an error.[5] A literal may name only some members, and a nested struct member can itself be set by a struct literal.[6][7][8][9][10][11]

### Types

A `.{...}` literal takes its type from where it is used, and is checked against that type. A literal passed as an argument can be tested against each overload of the procedure, and stays unresolved until its type is known. Where nothing gives a type, it is an error.[12][13][14][15][16]

### Constant values

When every value in a struct literal is constant, the literal is a compile-time constant, and a literal with non-constant values is valid only in imperative code. The type named before the braces must be a constant type whose members are known.[17][18][19]

## Array literals

### Forms

`.[` follows the element type in a typed array literal, as in this declaration. An array of struct literals keeps its type prefix while the literals inside it need no type name, and an array literal can be an element of a typed struct literal.[4][20][21]

```jai
typelist := string.["url/url", "text/uri-list", "text/plain", "application/octet-stream"];
```

An untyped array literal takes the form `[a, b, c]`, with no leading dot, and can initialise a typed constant. The older form `.[a, b, c]` with a leading dot is dropped from newer Jai.[20][22]

### Elements

Array literals are flat, so they cannot describe a recursive tree. The compiler derives an array literal's type from its elements, which need not be constant in imperative code. A literal with fewer elements than a fixed-size array type needs is an error.[23][24][25][26][27]

### Overloads

If several overloads accept arrays and the literal does not tell them apart, the call is ambiguous and the literal needs a type. An array literal whose elements are procedures is allowed, and an array literal can stay unresolved until the compiler knows its type.[15][28][29]

## Storage of literals

A struct literal whose address is taken, as in `*Vector4.{}`, gives a pointer to writable storage. Each evaluation of the expression builds a new literal, so a write through the pointer never shows in a later evaluation, and two such expressions never share storage. Array literals are allocated in writable global data, not in the read-only data section, with the compiler setting their base address.[30][31][32]

## Default values

### Member defaults

Any member of a struct can have a default value, written `name := value` or `name: Type = value`, and the defaults apply whenever the struct is initialized, without a separate step.[33][34][35][36]

### Initialization

A member without a default is zeroed, unless it is marked uninitialized with `---`, and the initializer the compiler generates sets the declared defaults.[37][38][39][40][41]

A value declared with `= ---` is left uninitialized, and no default applies to it.[42][43]

```jai
component: [2] float = ---;
```

Default values are constants, so an initializer can copy them as a block of static data instead of running code.[44][45][46]

[1]: @valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming 3:26:57
[2]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 2:25:23
[3]: @jblow-stream-2021-03-21-spooky-halloween-documentating-snacks-starring 2:31:33
[4]: @corpus-commits-2026-12-04-3-remove-extra-dot-syntax-dbechrd-jai
[5]: @jblow-stream-2026-06-18-compilerrrrr 0:04:28
[6]: @jblow-stream-2025-03-19-macrodata-refinement 0:22:57
[7]: @andreherman-2026-11-18-pong-from-scratch-jai-1 0:45:40
[8]: @tsoding-daily-2021-07-02-writing-text-editor 1:11:21
[9]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 2:25:31
[10]: @jblow-stream-2020-06-22-programming-compiler-stuff-struct-literals 0:04:55
[11]: @andreherman-2026-11-18-pong-from-scratch-jai-1 0:46:00
[12]: @jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-zv5ws7uzja 4:54:05
[13]: @jblow-stream-2021-08-04-harvey-dent-can-we-trust-him 1:03:05
[14]: @jblow-stream-2025-02-26-delivering-value-people 2:17:41
[15]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 2:42:50
[16]: @tsoding-daily-2026-11-14-webdev-jai 0:17:38
[17]: @jblow-stream-2025-03-19-macrodata-refinement 0:22:56
[18]: @jblow-2024-01-26-discussion-casey-muratori-about-how-easy 2:25:43
[19]: @jblow-2019-08-13-refactoring-portions-code-generator 0:29:32
[20]: @corpus-commits-2026-12-01-array-syntax-yanchith-editor
[21]: @jblow-stream-2022-07-07-bananas-resurrections 3:21:13
[22]: @jblow-stream-value 2:37:57
[23]: @reddit-2023-02-10-transcript-december-2022-qa-j7yhgr7
[24]: @jblow-stream-2023-08-23-compiler-short-stream 0:17:49
[25]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 1:07:30
[26]: @jblow-stream-2023-05-03-compiler-q-plus-chai-ice-cream 1:47:34
[27]: @jblow-stream-2021-03-22-sidney-coleman-tuesdays-2 3:03:56
[28]: @jblow-stream-2021-11-01-delivering-value-people-also-tea 2:24:11
[29]: @jblow-stream-2022-01-01-making-value-people 3:10:40
[30]: @hywlzx/breakout-jai game.jai:43
[31]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 3:30:31
[32]: @jblow-stream-2020-12-03-programming-compiler-stuff-maybe-ship 2:23:34
[33]: @jblow-stream-2021-12-10-documenting-continued 0:54:14
[34]: @jblow-stream-2021-11-22-if-jackass 1:30:32
[35]: @andreherman-2026-12-02-space-invaders-from-scratch-sprite-system 0:45:10
[36]: @jblow-stream-2024-09-30-overhead-mappy 0:25:04
[37]: @valigo-2026-05-19-world-not-ready-jai 0:30:26
[38]: @valigo-2025-01-17-releasing-else-return-macros-today 2:14:36
[39]: @jblow-2017-07-10-constructors-destructors 0:16:50
[40]: @jblow-stream-2020-07-23-programming-ocean-antics 3:30:46
[41]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 1:58:18
[42]: @jblow-stream-2021-03-24-making-gains-2 3:32:19
[43]: @jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party 2:12:58
[44]: @jblow-stream-2019-01-29-compiler-progress-report-demo 1:17:35
[45]: @jblow-stream-2020-07-23-compiler-lets-fixing-bugs-found-by 2:04:36
[46]: @valigo-2025-10-22-automatic-error-handling-crazy-jai 1:16:25
