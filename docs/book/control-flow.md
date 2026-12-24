# Switches, loops and `defer`

The calculator currently identifies an operator by its character, and `apply` works through a chain of `if`s that ends by assuming anything left over must be division. That holds up only as long as nobody adds an operator, and we're about to add one, `^` for powers, along with `x` as a second way of writing multiplication.

## Naming the operators

An `enum` lists the values a type can have:

```jai program=calculator/control-flow.jai
Operator :: enum {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
    POWER;
}
```

A member is written `Operator.ADD`, or just `.ADD` wherever the compiler already knows which enum you're talking about, as in a comparison, an argument or a `return`. That's why the chains can now say which operators they want with `.[.ADD, .SUBTRACT]`, an array literal, where they used to pass a string of characters.

## Switching on a value

Turning characters into operators is a choice between several constants, and for that you write `if value == {` followed by one `case` for each of them:

```jai program=calculator/control-flow.jai
// The operator at `pos` or after some spaces, and the position just after it.
read_operator :: (source: string, pos: int) -> op: Operator, found: bool, next: int {
    at := skip_spaces(source, pos);
    if at == source.count return .ADD, false, at;

    if source[at] == {
        case #char "+"; return .ADD, true, at + 1;
        case #char "-"; return .SUBTRACT, true, at + 1;
        case #char "x"; #through;
        case #char "*"; return .MULTIPLY, true, at + 1;
        case #char "/"; return .DIVIDE, true, at + 1;
        case #char "^"; return .POWER, true, at + 1;
    }

    return .ADD, false, at;
}
```

A case ends where the next one begins, without anything like a `break` at the bottom. When you do want two values to share a body, as `x` and `*` do here, you write `#through;` as the case's last statement to carry on into the following case. Case values have to be constants, and they aren't limited to numbers: strings work too, and a bare `case;` catches whatever wasn't listed.

```jai
#import "Basic";

main :: () {
    for string.["help", "quit", "2 + 2"] {
        if it == {
            case "help"; print("type an expression, or quit\n");
            case "quit"; print("bye\n");
            case;        print("evaluating %\n", it);
        }
    }
}
```

## Making sure nothing is missed

With the operators in an enum, `apply` can be a switch as well, and here it pays to add `#complete`:

```jai program=calculator/control-flow.jai
apply :: (op: Operator, a: float64, b: float64) -> float64 {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
        case .POWER; return pow(a, b);
    }

    return 0;
}
```

`#complete` asks the compiler to check that every member of the enum has a case. Without it, a switch quietly does nothing for a value it doesn't list, which in `apply` would mean that a newly added operator evaluates to 0 and you find out by noticing a wrong answer. Here is what happens instead if `POWER` is added to the enum and `apply` is forgotten:

```jai compile_fail program=calculator/fails/control-flow.jai
apply :: (op: Operator, a: float64, b: float64) -> float64 {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
    }

    return 0;
}
```

The `pow` comes from the `Math` module. As for where `^` goes in the grammar, it binds tighter than `*`, and it groups from the right, so that `2 ^ 3 ^ 2` means `2 ^ 9`. That doesn't fit `read_chain`, which combines from the left, so it gets a procedure of its own between `read_product` and `read_value`, one that reads the exponent by calling itself:

```jai program=calculator/control-flow.jai
// A power groups from the right: `2 ^ 3 ^ 2` is `2 ^ 9`.
read_power :: (source: string, pos: int, trace: bool) -> value: float64, next: int, ok: bool {
    value, next, ok := read_value(source, pos, trace);
    if !ok return value, next, false;

    op, found, after := read_operator(source, next);
    if !found || op != .POWER return value, next, true;

    exponent: float64;
    exponent, next, ok = read_power(source, after, trace);
    if !ok return 0, next, false;

    value = apply(.POWER, value, exponent);
    if trace show_step(source, pos, next, value);

    return value, next, true;
}
```

## Loops

`main` now has a list of input lines, some of which are blank or comments, and skips those with `continue`:

```jai program=calculator/control-flow.jai
    inputs := string.["# the basics", "2 + 3 * 4", "10 / 4", "", "6 x 7", "2 ^ 3 ^ 2", "2 *"];

    for inputs {
        if !it.count || it[0] == #char "#" continue;

        value, ok := evaluate(it);
        if ok print("% = %\n", it, value);
        else print("%: not an expression\n", it);
    }
```

A `for` over an array has a few more forms than we need here. Writing `for value, index: numbers` names the element and its position, which matters once loops are nested and there would otherwise be two things called `it`. `for *` gives you a pointer to each element so that you can change it in place, and `for <` goes from the back to the front. In a resizable array you can also `remove` the current element, which is quick because the last element is moved into the gap, at the price of the order.

```jai
#import "Basic";

main :: () {
    numbers: [..] int;
    defer array_free(numbers);
    array_add(*numbers, 1, 2, 4, 6, 7, 8, 9);

    for numbers if it % 2 == 0 remove it;
    print("odd: %\n", numbers);

    for * numbers it.* *= 10;
    for < value, index: numbers print("% is %\n", index, value);
}
```

A plain `break` or `continue` applies to the innermost loop. To get out of an outer one, name the variable of the loop you mean:

```jai
#import "Basic";

main :: () {
    for row: 1..9 {
        for column: row..9 {
            if row * column == 42 {
                print("% x % = 42\n", row, column);
                break row;
            }
        }
    }
}
```

A `while` loop can be named this way too if its condition is a declaration, `while x := next_value()`, which also keeps looping for as long as the value it declares is true or non-zero.

## `defer`

`defer` puts off a statement until the enclosing scope ends. It runs however the scope is left, whether by falling off the end, by `return` or by `break`, and when there are several, the last one deferred runs first.

```jai
#import "Basic";

visit :: (id: int) -> bool {
    print("opening %\n", id);
    defer print("closing %\n", id);

    if id < 0 return false;

    defer print("saving %\n", id);
    print("working on %\n", id);
    return true;
}

main :: () {
    visit(1);
    visit(-1);
}
```

The second call returns before reaching the `defer` that saves, so only the closing happens. The deferred statement is also evaluated when it runs, not when it's written, so it sees whatever values the variables hold by then.

Releasing things is the most common use, like the `defer array_free(numbers);` above, but it suits any change that has to be undone. The calculator's trace indents each step by how deeply it's parenthesized, using a global counter that `read_value` raises on the way into parentheses:

```jai program=calculator/control-flow.jai
    if source[start] == #char "(" {
        depth += 1;
        defer depth -= 1;

        value, next, ok := read_sum(source, start + 1, trace);
        close := skip_spaces(source, next);

        if !ok || close == source.count || source[close] != #char ")" return 0, close, false;

        return value, close + 1, true;
    }
```

That block can be left in two places, and a missing decrement on either would leave every later trace indented too far. With `defer`, the decrement is written once, next to the increment it undoes. (The `defer` belongs to the braces of the `if`, so it runs as soon as they're left, not at the end of `read_value`.)

The [control flow reference](../spec/statements/control-flow.md) lists the remaining rules for loops and cases.
