# Switches, loops and defer

calc's tokens have characters for kinds, with `#char "0"` meaning "a number" and `0` meaning "the end", and its operators are a chain of `if`s that nothing checks. This chapter gives the kinds names with an enum, turns the chains into switches, lets the compiler check that every operator is handled, and adds tracing that cannot be skipped by an early `return`.

Jai has no `switch` keyword. Comparing one value against many is a form of `if`, with cases that never fall through by accident.

## if == as a switch

`if value == { ... }` lists cases. Each `case` takes a constant and runs until the next `case`; a bare `case;` is the default. calc's operators become an enum, a set of named values written with a leading dot where the type is known ([Structs, enums and unions](structs-and-enums.md) covers enums in full), and a switch maps each character to one:

```jai
#import "Basic";

Operator :: enum {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
}

operator_of :: (c: u8) -> op: Operator, ok: bool {
    if c == {
        case #char "+"; return .ADD, true;
        case #char "-"; return .SUBTRACT, true;
        case #char "x"; #through;
        case #char "*"; return .MULTIPLY, true;
        case #char "/"; return .DIVIDE, true;
        case; return .ADD, false;
    }
}

main :: () {
    for "+x*/$" {
        op, ok := operator_of(it);
        if ok print("% is %\n", string.{ 1, *it }, op);
        else print("% is not an operator\n", string.{ 1, *it });
    }
}
```

A case runs only its own statements. To continue into the next case's statements, end a case with `#through`, which is how `x` and `*` both multiply above. A forgotten `break` cannot run the wrong case, because there is nothing to forget.

The switch works on integers, enums, strings and types. Case values must be constants and may not repeat; switching on a struct or an array is an error. A calc prompt could take commands as well as expressions:

```jai
#import "Basic";

main :: () {
    for string.["help", "quit", "1 + 1"] {
        if it == {
            case "help"; print("type an expression, or quit\n");
            case "quit"; print("bye\n");
            case; print("evaluate %\n", it);
        }
    }
}
```

## #complete

Marking a switch on an enum `#complete` makes the compiler check that every value has a case. A default `case;` does not count, so adding a value to the enum later points at every switch that needs updating. Here calc has just learned `^`, and `POWER` was added to the enum and to the tokenizer, but not to `apply`:

```jai compile_fail
#import "Basic";

Operator :: enum {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
    POWER;
}

apply :: (op: Operator, a: int, b: int) -> int {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
    }

    return 0;
}

main :: () {
    print("%\n", apply(.POWER, 2, 10));
}
```

The build stops at the switch and names `POWER`. Add the case and it compiles:

```jai fragment
        case .POWER;
            result := 1;
            for 1..b result *= a;
            return result;
```

A value outside the enum's members can still reach the switch at run time, through a cast; a `#complete` switch with no default then stops the program with a message instead of running no case.

## More than counting

Over an array, `for` gives each element as `it` and its index as `it_index`. Naming both, `for value, index: array`, replaces the two names. Two prefixes change the walk: `for *` gives a pointer to each element, so the body can change the array, and `for <` walks backwards.

Inside a `for` over a resizable array, `remove it;` deletes the current element. calc collects its inputs in a resizable array (`[..] string`, from [Arrays and strings](arrays-and-strings.md)) and drops the blank ones:

```jai
#import "Basic";

main :: () {
    inputs: [..] string;
    defer array_free(inputs);
    array_add(*inputs, "1 + 1", "", "2 * 3", "", "4 - 1");

    for inputs if it == "" remove it;
    for input, index: inputs print("%: %\n", index, input);

    for *inputs if it.* == "2 * 3" then it.* = "6"; // it is a pointer to the element
    print("%\n", inputs);
}
```

`remove` moves the last element into the hole, which keeps removal cheap but does not keep the order, and the moved element is visited next. That is why `4 - 1` now comes second; `array_ordered_remove_by_index` keeps the order. `while name := condition` binds the condition's value to `name` and names the loop, so `break name` can leave it from inside a nested loop. A `for` over your own data structure goes through a macro you write, covered in [Macros and custom iteration](macros.md).

## defer

`defer` schedules a statement for the end of the enclosing block, however the block ends: falling off the end, `return`, `break` or `continue`. Several `defer`s run in reverse order, last first. `defer array_free(inputs);` above frees the array when `main` ends, written next to the declaration it undoes.

calc's `evaluate` has four `return`s, three of them for errors. Its trace should print a closing line on every one of them, and one `defer` does that:

```jai
#import "Basic";

evaluate :: (source: string, trace: bool) -> ok: bool {
    if trace print("> %\n", source);
    defer if trace print("< %\n", source);

    if source.count == 0 return false;
    if source[0] == #char "+" return false;
    if trace print("  working on %\n", source);
    return true;
}

main :: () {
    evaluate("1 + 1", trace = true);
    evaluate("+ 1", trace = true);

    for 1..2 {
        defer print("  end of round %\n", it);
        print("round %\n", it);
    }
}
```

The early `return` for `+ 1` still prints the closing line. A `return` added later cannot skip it either. A `defer` only runs if it was reached: one written after an early `return` does not run on that return.

`defer` works on blocks, not on objects. Nothing runs when a struct goes out of scope or is copied, which keeps copies cheap and makes every cleanup visible in the code.

## calc so far

Tokens now have an enum kind, operators an enum of their own, and `apply` a `#complete` switch. `^` is a new operator:

```jai
#import "Basic";

Token_Kind :: enum {
    END;
    NUMBER;
    OPERATOR;
    UNKNOWN;
}

Operator :: enum {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
    POWER;
}

main :: () {
    inputs: [..] string;
    defer array_free(inputs);

    array_add(*inputs, "12 + 30 - 2", "", "6 x 7", "2 ^ 10", "", "1 + 2 * 3", "4 $ 4");
    for inputs if it == "" remove it;

    for inputs {
        result, ok := evaluate(it, trace = it_index < 2);
        if ok print("% = %\n", it, result);
        else print("%: not an expression\n", it);
    }
}

evaluate :: (source: string, trace := false) -> result: int, ok: bool {
    if trace print("> %\n", source);
    defer if trace print("< %\n", source);

    kind, total, _, pos := next_token(source, 0);
    if kind != .NUMBER return 0, false;

    while true {
        op_kind, _, op, after_op := next_token(source, pos);
        if op_kind == .END break;
        if op_kind != .OPERATOR return 0, false;

        number_kind, value, _, after_number := next_token(source, after_op);
        if number_kind != .NUMBER return 0, false;

        total = apply(op, total, value);
        if trace print("  % % -> %\n", op, value, total);
        pos = after_number;
    }

    return total, true;
}

next_token :: (source: string, pos: int) -> kind: Token_Kind, value: int, op: Operator, next: int {
    i := pos;
    while i < source.count && source[i] == #char " " i += 1;
    if i == source.count return .END, 0, .ADD, i;

    c := source[i];
    if c == {
        case #char "+"; return .OPERATOR, 0, .ADD, i + 1;
        case #char "-"; return .OPERATOR, 0, .SUBTRACT, i + 1;
        case #char "x"; #through;
        case #char "*"; return .OPERATOR, 0, .MULTIPLY, i + 1;
        case #char "/"; return .OPERATOR, 0, .DIVIDE, i + 1;
        case #char "^"; return .OPERATOR, 0, .POWER, i + 1;
    }

    if !is_digit(c) return .UNKNOWN, 0, .ADD, i + 1;

    value := 0;
    while i < source.count && is_digit(source[i]) {
        value = value * 10 + (source[i] - #char "0");
        i += 1;
    }

    return .NUMBER, value, .ADD, i;
}

apply :: (op: Operator, a: int, b: int) -> int {
    if #complete op == {
        case .ADD; return a + b;
        case .SUBTRACT; return a - b;
        case .MULTIPLY; return a * b;
        case .DIVIDE; return a / b;
        case .POWER;
            result := 1;
            for 1..b result *= a;
            return result;
    }

    return 0;
}
```

calc still applies operators from left to right, so `1 + 2 * 3` is 9. It cannot read parentheses either. Both need the expression as a tree, and `next_token` already returns four results that every caller has to unpack. The next chapter adds structs for tokens and nodes.

The [control flow reference](../language/control-flow.md) lists every loop and case rule.
