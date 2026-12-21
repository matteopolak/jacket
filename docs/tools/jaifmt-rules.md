# Formatting

Every change `jaifmt` (and `jacket fmt`) makes, with the code before and after. The formatter moves line breaks, indentation and spaces, and never changes what a program means: output whose tokens differ from the input is refused. Lines are never re-wrapped; a trailing comma decides how a list is laid out. [jaifmt](jaifmt.md) says how to run it and where settings live.

What every run does is on this page. The settings change the details; they go in the `[format]` table of the nearest `jacket.toml`:

```toml
[format]
indent-width = 2
blank-line-before-return = true
```

## Indentation

Each line is indented by how deeply it is nested in `{ }`, `( )` and `[ ]`. Continuation lines keep their offset from the line they continue.

```jai before
main :: () {
for i: 0..2 {
if i == 1 {
          print("%\n", i);
}
}
}
```

```jai after
main :: () {
    for i: 0..2 {
        if i == 1 {
            print("%\n", i);
        }
    }
}
```

## Bodies on their own lines

A non-empty `{ }` body is split onto its own lines. Literals (`.{ }`, `.[ ]`) follow [their trailing comma](#lists).

```jai before
main :: () {
    if ready { start(); }
    point := Vector2.{ 1, 2 };
}
```

```jai after
main :: () {
    if ready {
        start();
    }
    point := Vector2.{ 1, 2 };
}
```

## One statement per line

Statements on one line separated by `;` go on lines of their own.

```jai before
main :: () {
    x := 1; y := 2; z := x + y;
}
```

```jai after
main :: () {
    x := 1;
    y := 2;
    z := x + y;
}
```

## Spacing

Between two tokens there is either no space or one, following the standard library's style. Nothing is aligned with runs of spaces. A flag on a keyword is written against it: `cast,no_check(u8)`, `xx,force`, `defer,scope(caller)`.

```jai before
main :: () {
    x:=add(1 ,2)*3;
    name   :   string = "jai";
    b := cast, no_check (u8) x;
}
```

```jai after
main :: () {
    x := add(1, 2) * 3;
    name: string = "jai";
    b := cast,no_check(u8) x;
}
```

## Lists

The comma after the last item of a list, in call arguments, parameter and return lists, and `.{ }`, `.[ ]` and `{ }` literals, picks its layout. With the comma, every item is on its own line and the closing bracket is on a line of its own. The items of an array literal that has no named items stay on the lines they were written on.

```jai before
main :: () {
    add(1, 2,
        3,);
    origin := Point.{ x = 0, y = 0, };
    identity := float.[1, 0,
        0, 1,];
}
```

```jai after
main :: () {
    add(
        1,
        2,
        3,
    );
    origin := Point.{
        x = 0,
        y = 0,
    };
    identity := float.[
        1, 0,
        0, 1,
    ];
}
```

Without the comma, a list written over several lines is joined onto one line when the result is within [max-width](#max-width). A list that doesn't fit, holds a comment or a `{ }` body, or has a line break inside an item or a directive just before a comma keeps its line breaks. Each list follows its own comma.

```jai before
main :: () {
    add(1, 2,
        3);
    add(first_argument_that_is_long,
        second_argument_that_is_long, third_argument_that_is_long, fourth_argument_that_is_long);
}
```

```jai after
main :: () {
    add(1, 2, 3);
    add(first_argument_that_is_long,
        second_argument_that_is_long, third_argument_that_is_long, fourth_argument_that_is_long);
}
```

A comma after a return type separates the list's items, unless the text up to the next `,` or closing bracket reaches a `{`, which makes it another return value. See [Lists](jaifmt.md#lists) for the whole rule.

```jai before
apply :: (cb: (int) -> int,
    x: int) {}
main :: () {
    run(.{ parse = (s: string) -> int, bool { return 0, true; }, name = "a", });
}
```

```jai after
apply :: (cb: (int) -> int, x: int) {}

main :: () {
    run(.{
        parse = (s: string) -> int, bool {
            return 0, true;
        },
        name = "a",
    });
}
```

## Braces

A `{` alone on a line joins its header, and `else` joins the `}` before it. `brace-style` turns this off.

```jai before
main :: () {
    if ok
    {
        go();
    }
    else
    {
        stop();
    }
}
```

```jai after
main :: () {
    if ok {
        go();
    } else {
        stop();
    }
}
```

## Blank lines

Trailing spaces go, a run of blank lines is cut to `max-blank-lines`, and a file ends with one newline. Blank lines between statements are kept, never removed.

```jai before
main :: () {
    a();   




    b();
}
```

```jai after
main :: () {
    a();


    b();
}
```

## Comments and strings

Comments keep their place and text. Strings, here-strings, `#asm` bodies and everything between `// jaifmt: off` and `// jaifmt: on` are left exactly as written, except that blanks ending a here-string's header lines are dropped (they are outside the literal). The one exception is the Jai in fenced blocks inside `//` comments, which is formatted too (see [format_doc_examples](#format-doc-examples)).

```jai before
main :: () {
    // jaifmt: off
    table := int.[1,0,
                   0,1];
    // jaifmt: on
    x:=1;   // kept
}
```

```jai after
main :: () {
    // jaifmt: off
    table := int.[1,0,
                   0,1];
    // jaifmt: on
    x := 1; // kept
}
```

## Settings

Each key of `[format]`, with an example of what it does.

### indent-width

Spaces per level of nesting, 1 to 16. Default 4.

```jai before
main :: () {
    if ok {
        go();
    }
}
```

```jai after indent-width=2
main :: () {
  if ok {
    go();
  }
}
```

### case-indent

How far `case` lines sit inside `if x == {`, 0 to 16. Default: `indent-width`.

```jai before
main :: () {
    if x == {
        case 1; one();
        case; other();
    }
}
```

```jai after case-indent=0
main :: () {
    if x == {
    case 1; one();
    case; other();
    }
}
```

### case-body-indent

How far statements under a `case` sit, 0 to 16. Default: `indent-width`.

```jai before
main :: () {
    if x == {
        case 1;
            one();
            more();
    }
}
```

```jai after case-body-indent=2
main :: () {
    if x == {
        case 1;
          one();
          more();
    }
}
```

### max-blank-lines

The longest run of blank lines kept, 0 to 100. Default 2.

```jai before
main :: () {
    a();


    b();
}
```

```jai after max-blank-lines=1
main :: () {
    a();

    b();
}
```

### brace-style

`"same_line"` (the default) joins a lone `{` to its header and `else` to the `}` before it. `"preserve"` leaves them where they are.

```jai before
main :: () {
    if ok
    {
        go();
    }
}
```

```jai after brace-style="preserve"
main :: () {
    if ok
    {
        go();
    }
}
```

### blank-lines-between-items

A blank line around file-level items that span several lines, and around groups of imports. On by default; `false` turns it off.

```jai before
#import "Basic";
main :: () {
    go();
}
go :: () {
    print("go\n");
}
```

```jai after
#import "Basic";

main :: () {
    go();
}

go :: () {
    print("go\n");
}
```

### blank-line-after-declarations

In code, a blank line after a run of declarations. Off by default.

```jai before
main :: () {
    width := 640;
    height := 480;
    open_window(width, height);
    clear_screen();
    present();
}
```

```jai after blank-line-after-declarations=true
main :: () {
    width := 640;
    height := 480;

    open_window(width, height);
    clear_screen();
    present();
}
```

### blank-lines-around-blocks

In code, a blank line before and after a statement with a block body. Off by default.

```jai before
main :: () {
    start();
    for 0..2 {
        step(it);
    }
    stop();
}
```

```jai after blank-lines-around-blocks=true
main :: () {
    start();

    for 0..2 {
        step(it);
    }

    stop();
}
```

### blank-line-between-cases

In an `if x == {` switch, a blank line before a `case` that follows a multi-line arm. Off by default.

```jai before
main :: () {
    if x == {
        case 1;
            one();
            more();
        case 2;
            two();
    }
}
```

```jai after blank-line-between-cases=true
main :: () {
    if x == {
        case 1;
            one();
            more();

        case 2;
            two();
    }
}
```

### blank-line-before-comments

In code, a blank line above a comment that follows code. Off by default.

```jai before
main :: () {
    start();
    // Now the work.
    work();
}
```

```jai after blank-line-before-comments=true
main :: () {
    start();

    // Now the work.
    work();
}
```

### blank-line-after-guards

In code, a blank line after a one-line `if`, `for` or `while`. Off by default.

```jai before
load :: (path: string) -> bool {
    if !path return false;
    if !exists(path) return false;
    data := read(path);
    parse(data);
    return true;
}
```

```jai after blank-line-after-guards=true
load :: (path: string) -> bool {
    if !path return false;
    if !exists(path) return false;

    data := read(path);
    parse(data);
    return true;
}
```

### blank-line-before-return

In code, a blank line above a `return`. Off by default.

```jai before
save :: (path: string) -> bool {
    file := open(path);
    write(file, header);
    write(file, body);
    close(file);
    return true;
}
```

```jai after blank-line-before-return=true
save :: (path: string) -> bool {
    file := open(path);
    write(file, header);
    write(file, body);
    close(file);

    return true;
}
```

### format-doc-examples

Formats the code in `jai` fenced blocks inside `//` comments, such as the examples in doc comments. On by default.

A block is formatted with the file's settings, and its comment prefix and indentation stay. A `[doc.format]` table overrides any of them for the examples only (see below). A block with a `main` is formatted as a file; any other block as the body of a procedure, the way `jacket test` runs it. The fence line and its options (`no_run`, `only(linux)`) are never touched.

A block is left exactly as written when its fence has `ignore` or `compile_fail`, when it contains `// jaifmt: off`, when it lies in a `// jaifmt: off` region, when it does not parse, or when formatting it twice would not give the same text.

```jai before
// Adds two numbers.
//
// ```jai
// total:=add(1,2);
// if total>2{
// print("big\n");
// }
// ```
add :: (a: int, b: int) -> int {
    return a + b;
}
```

```jai after
// Adds two numbers.
//
// ```jai
// total := add(1, 2);
// if total > 2 {
//     print("big\n");
// }
// ```
add :: (a: int, b: int) -> int {
    return a + b;
}
```

With `format-doc-examples = false` the comments stay as written.

Short examples can look airy under the blank-line options. `[doc.format]` takes the same keys as `[format]` except `ignore` and `format-doc-examples`, and each one set there wins over `[format]` inside doc examples; the keys left out are inherited.

```toml
[format]
blank-line-after-declarations = true

[doc.format]
blank-line-after-declarations = false
```

### max-width

The widest line a list may be joined onto (see [Lists](#lists)), and the length `jaifmt --verbose` reports lines over. Default 100. Lines are never re-wrapped.

### ignore

Globs, relative to the `jacket.toml`, of files `jaifmt` skips: `ignore = ["generated/**"]`.
