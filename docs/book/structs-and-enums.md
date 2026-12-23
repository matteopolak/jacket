# Structs, enums and unions

The signatures in the calculator have been getting long. Every reading procedure takes the source, a position and a trace flag, and hands back a value, another position and whether it worked, although the source never changes and the position is really one piece of state that everyone shares. A struct lets us keep those together.

## Structs

A struct lists named members, each with a type, a default value or both. A member that isn't given a default starts at zero, like any other variable:

```jai
#import "Basic";

Settings :: struct {
    precision := 6;
    name: string = "default";
    trace: bool;
}

main :: () {
    standard: Settings;
    verbose := Settings.{ precision = 12, trace = true };

    copy := verbose;
    copy.precision = 2;

    print("%\n%\n%\n", standard, verbose, copy);
}
```

`Settings.{ ... }` is a struct literal. You can name the members you care about, as here, or give all of them in order, and where the type is already known, as in a `return` or an argument, the name can be left out and `.{ ... }` is enough. Structs are values, so assigning one copies it, and changing `copy` leaves `verbose` as it was.

For the calculator, the source and the position become a `Lexer`, and what it produces becomes a `Token`, a kind with whatever extra information that kind needs:

```jai program=calculator/structs-and-enums.jai
Lexer :: struct {
    source: string;
    pos: int;
}
```

Procedures that move the lexer along take a `*Lexer`, a pointer to it, so that they change the caller's lexer and not a copy. The caller writes `*lexer` to take the address, and a `.` reaches through a pointer to its members in the same way as on the struct itself.

```jai program=calculator/structs-and-enums.jai
next_token :: (lexer: *Lexer) -> Token {
    using lexer;

    while pos < source.count && source[pos] == #char " " pos += 1;
    if pos == source.count return .{ kind = .END };

    c := source[pos];

    pos += 1;
```

The `using lexer;` line brings the members into scope, so that `pos` means `lexer.pos` for the rest of the procedure. `using` works on parameters, locals and members of other structs, and it's most useful where a procedure is mostly about one object. Peeking at the next token, which the parser does all the time, then comes down to remembering the position and putting it back:

```jai program=calculator/structs-and-enums.jai
// The next token, leaving the lexer where it was.
peek_token :: (lexer: *Lexer) -> Token {
    saved := lexer.pos;
    defer lexer.pos = saved;

    return next_token(lexer);
}
```

## Unions

A token that's a number needs a value, and one that's an operator needs to say which, but no token needs both. Members inside a `union` share the same memory:

```jai program=calculator/structs-and-enums.jai
Token :: struct {
    kind: Token_Kind;
    union {
        value: float64; // when kind is NUMBER
        op: Operator; // when kind is OPERATOR
    }
}
```

Written without a name inside a struct like this, the union's members are reached directly, as `token.value` and `token.op`. Nothing records which member was last written, and reading the other one reinterprets the same bytes, which is why the struct carries a `kind` next to it. A union can also be declared on its own:

```jai
#import "Basic";

Bits :: union {
    real: float64;
    whole: u64;
}

main :: () {
    bits: Bits;
    bits.real = 1.0;
    print("% bytes, % is stored as %\n", size_of(Bits), bits.real, formatInt(bits.whole, base = 16));
}
```

## A tree

So far the calculator has computed each result while reading it, which leaves nothing behind to inspect. From now on the reading procedures will build a tree instead, with a node for each number and each operation, and a second pass will evaluate it. Failure also gets simpler this way: a reader returns a pointer to a node, or `null` when it couldn't, and the `ok` result disappears.

The two kinds of node have a header in common and differ after it:

```jai program=calculator/structs-and-enums.jai
Node :: struct {
    kind: Node_Kind;
}

Number_Node :: struct {
    using #as base: Node;
    value: float64;
}

Binary_Node :: struct {
    using #as base: Node;
    op: Operator;
    left, right: *Node;
}
```

There's no inheritance involved, only a member of type `Node` with two things switched on. `using` makes its members available as though they were declared here, so that `number.kind` works, and `#as` lets the compiler convert to the member's type by itself, so a `*Number_Node` can be passed or returned wherever a `*Node` is wanted. Going the other way takes a `cast`, after looking at `kind` to find out what you have:

```jai program=calculator/structs-and-enums.jai
evaluate :: (node: *Node, show: Show) -> float64 {
    if #complete node.kind == {
        case .NUMBER;
            return (cast(*Number_Node) node).value;

        case .BINARY;
            using pair := cast(*Binary_Node) node;
            a := evaluate(left, show);
            b := evaluate(right, show);
            result := apply(op, a, b);

            if show & .STEPS print("  % % % -> %\n", a, symbol(op), b, result);

            return result;
    }

    return 0;
}
```

Nodes are allocated with `New`, which returns a pointer to a zeroed struct that stays around after the procedure returns:

```jai program=calculator/structs-and-enums.jai
binary :: (op: Operator, left: *Node, right: *Node) -> *Node {
    node := New(Binary_Node);
    node.kind = .BINARY;
    node.op = op;
    node.left = left;
    node.right = right;

    return node;
}
```

Nothing frees these yet, and [the next chapter but one](memory.md) deals with that.

With a tree in hand, `read_chain` keeps the shape it had, but instead of applying an operator it joins the two sides into a new node:

```jai program=calculator/structs-and-enums.jai
read_chain :: (lexer: *Lexer, operators: [] Operator, read_operand: Reader) -> *Node {
    left := read_operand(lexer);

    while left {
        token := peek_token(lexer);
        if token.kind != .OPERATOR || !array_find(operators, token.op) break;

        next_token(lexer);
        right := read_operand(lexer);
        if !right return null;

        left = binary(token.op, left, right);
    }

    return left;
}
```

A pointer used as a condition is true when it isn't null, which is what `while left` and `!right` rely on.

## Enums

Each member of an enum is a number underneath, counting up from 0 unless you say otherwise, and the type can be told how large that number is, as `Operator :: enum u8` does in the calculator. Printing a member prints its name, and you can cast in either direction:

```jai
#import "Basic";

Status :: enum u16 {
    OK :: 200;
    CREATED;
    NOT_FOUND :: 404;
}

main :: () {
    status := Status.CREATED;
    print("% is %, stored in % bytes\n", status, cast(int) status, size_of(Status));
    print("% is %\n", 404, cast(Status) 404);
}
```

A cast binds more loosely than the bitwise and shift operators and more tightly than the rest: `cast(u32) a << 16` casts `a << 16`, while `cast(s64) p - q` casts `p` alone. Parentheses say otherwise, as in `(cast(u32) a) << 16`.

A cast takes a number. To read a member from its name, say from a file, look the name up: `enum_names` lists the members' names and `enum_values_as_s64` their numbers, in the same order.

```jai
#import "Basic";

Status :: enum u16 {
    OK :: 200;
    NOT_FOUND :: 404;
}

status_named :: (name: string) -> Status, found: bool {
    for enum_names(Status) {
        if it == name return cast(Status) enum_values_as_s64(Status)[it_index], true;
    }
    return .OK, false;
}

main :: () {
    status, found := status_named("NOT_FOUND");
    print("% %\n", cast(int) status, found);
}
```

```text
404 true
```

When the members are options that can be combined, declare an `enum_flags` instead. Its members get one bit each, `|` joins them, and `&` asks whether one is set. The calculator takes one to say what to print besides the answer:

```jai program=calculator/structs-and-enums.jai
Show :: enum_flags {
    TREE;
    STEPS;
}
```

```jai program=calculator/structs-and-enums.jai
    value, ok := calculate("(8 - 2) / 3 + 1", .TREE | .STEPS);
    if ok print("= %\n", value);
```

The `show` parameter defaults to `0`, meaning no flags at all. Clearing one is a matter of `show &= ~.TREE`.

## Distinct types

A constant such as `Offset :: int;` is only another name for `int`, and the two mix freely. If you want the compiler to keep them apart, ask for a distinct type:

```jai compile_fail
#import "Basic";

Offset :: #type,distinct int;

main :: () {
    position: Offset = 4;
    length := 10;
    print("%\n", position + length);
}
```

A distinct type is stored like the one it was made from, and literals still work with it, so `position + 1` is an `Offset`. Mixing it with an ordinary `int` variable takes a `cast`, which is the point when both are numbers that mean different things.

The reference pages on [structs](../spec/structs/structs.md), [enums](../spec/types/enums.md) and [unions](../spec/types/unions.md) cover layout, notes and the rest.
