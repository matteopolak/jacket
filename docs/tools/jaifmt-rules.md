# Formatting

These are the changes `jaifmt` (and `jacket fmt`) makes, each with the code before and after. It moves line breaks, indentation and spaces and nothing else: it never re-wraps a line, a trailing comma decides how a list is laid out, and output whose tokens differ from the input is refused, so the program means what it did. [jaifmt](jaifmt.md) covers running it and where settings live.

The rules below apply on every run, and the settings further down change their details. Settings go in the `[format]` table of the nearest `jacket.toml`:

```toml
[format]
indent-width = 2
blank-line-before-return = true
```

## Indentation

A line is indented by how deeply it's nested in `{ }`, `( )` and `[ ]`, and a continuation line keeps its offset from the line it continues.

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

A `{ }` body with anything in it goes on lines of its own, while literals (`.{ }`, `.[ ]`) follow [their trailing comma](#lists).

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

Statements separated by `;` on one line are given a line each.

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

Tokens are separated by one space or none, in the style of the standard library, and nothing is aligned with runs of spaces. A flag on a keyword is written against it, as in `cast,no_check(u8)`, `xx,force` and `defer,scope(caller)`.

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

In call arguments, parameter and return lists and `.{ }`, `.[ ]` and `{ }` literals, the comma after the last item picks the layout. With it, every item gets a line and so does the closing bracket, though an array literal without named items keeps its items on the lines you wrote them on.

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

Without it, a list spread over several lines is joined if the result fits in [max-width](#max-width). It keeps its line breaks if it doesn't fit, holds a comment or a `{ }` body, breaks inside an item or has a directive just before a comma. Each list goes by its own comma.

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

A comma after a return type separates the list's items, unless the text up to the next `,` or closing bracket reaches a `{`, in which case it adds another return value ([the whole rule](jaifmt.md#lists)).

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

A `{` on a line of its own joins its header and `else` joins the `}` before it, unless `brace-style` says otherwise.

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

Trailing spaces are removed, runs of blank lines are cut to `max-blank-lines` and the file ends with one newline. A blank line between statements is never taken out altogether.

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

Comments keep their place and text. Strings, here-strings, `#asm` bodies and everything between `// jaifmt: off` and `// jaifmt: on` are left as written, except that blanks ending a here-string's header lines are dropped, those being outside the literal. The other exception is Jai in fenced blocks inside `//` comments, which is formatted too ([format_doc_examples](#format-doc-examples)).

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

The keys of `[format]`, each with what it changes.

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

How far `case` lines sit inside `if x == {`, from 0 to 16. Default: `indent-width`.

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

How far the statements under a `case` sit, from 0 to 16. Default: `indent-width`.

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

The longest run of blank lines that is kept, from 0 to 100. Default 2.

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

With `"same_line"`, the default, a lone `{` joins its header and `else` joins the `}` before it, and with `"preserve"` they stay where you put them.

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

Puts a blank line around top-level items that span several lines and around groups of imports. On unless set to `false`.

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

Adds a blank line after a run of declarations in a body. Off by default.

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

Adds a blank line before and after a statement that has a block body. Off by default.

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

Adds a blank line before a `case` in an `if x == {` when the arm above it has several lines. Off by default.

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

Adds a blank line above a comment that follows code. Off by default.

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

Adds a blank line after a one-line `if`, `for` or `while`. Off by default.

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

Adds a blank line above a `return`. Off by default.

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

Formats the code in `jai` fences inside `//` comments, such as the examples in doc comments. On by default.

A block is formatted with the file's settings, overridden by any set in `[doc.format]` (below), and keeps its comment prefix and indentation. One with a `main` is formatted as a file and any other as the body of a procedure, which is how `jacket test` runs it, and the fence line with its options (`no_run`, `only(linux)`) is never touched.

It's left exactly as written if its fence says `ignore` or `compile_fail`, if it contains `// jaifmt: off` or sits in such a region, if it doesn't parse, or if formatting it twice wouldn't give the same text.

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

The blank-line options can make a short example look sparse, so `[doc.format]` takes the keys of `[format]`, apart from `ignore` and `format-doc-examples`, for examples only. A key set there wins, and the rest are inherited.

```toml
[format]
blank-line-after-declarations = true

[doc.format]
blank-line-after-declarations = false
```

### max-width

The widest line a list may be joined onto ([Lists](#lists)), and the length past which `jaifmt --verbose` reports a line. Default 100. No line is ever re-wrapped.

### ignore

Files for `jaifmt` to skip, as globs relative to the `jacket.toml`: `ignore = ["generated/**"]`.
