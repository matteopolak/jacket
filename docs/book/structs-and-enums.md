# Structs, enums and unions

`next_token` returns four results, and every caller unpacks all of them. It evaluates as it reads, so `1 + 2 * 3` comes out as 9: by the time it sees `*`, it has already added. The fix is to read the whole expression into a tree first, with `*` below `+`, and evaluate the tree. A token becomes a struct, and the tree is made of node structs that share a common base.

A Jai struct is plain data with no methods, constructors or destructors. Instead of inheritance it has `using`, which pulls one struct's members into another, and `#as`, which lets the outer struct pass where the inner one is expected.

## Structs and literals

Members are declared like variables, and a member with a value starts with it. `.{ ... }` is a struct literal; it takes its type from where it goes, so the type name is often left out. Members a literal leaves out keep their starting values. The tokenizer's state becomes a `Lexer`, and `next_token` takes a pointer to it so it can move `pos` forward:

```jai
#import "Basic";

Token :: struct {
    kind: enum { END; NUMBER; OPERATOR; };
    value: int;
    symbol: u8;
}

Lexer :: struct {
    source: string;
    pos: int;
}

next_token :: (lexer: *Lexer) -> Token {
    while lexer.pos < lexer.source.count && lexer.source[lexer.pos] == #char " " lexer.pos += 1;
    if lexer.pos == lexer.source.count return .{ kind = .END };

    c := lexer.source[lexer.pos];
    lexer.pos += 1;
    if !is_digit(c) return .{ kind = .OPERATOR, symbol = c };

    value := cast(int) (c - #char "0");
    while lexer.pos < lexer.source.count && is_digit(lexer.source[lexer.pos]) {
        value = value * 10 + (lexer.source[lexer.pos] - #char "0");
        lexer.pos += 1;
    }
    return .{ kind = .NUMBER, value = value };
}

main :: () {
    lexer := Lexer.{ source = "12 + 345" };

    while true {
        token := next_token(*lexer);
        if token.kind == .END break;
        print("%\n", token);
    }

    copy := lexer; // assignment copies the whole struct
    copy.pos = 0;
    print("lexer at %, copy at %\n", lexer.pos, copy.pos);
}
```

`*lexer` is the address of `lexer`, and `*Lexer` is the type of a pointer to a `Lexer`. `.` reaches members through a pointer as well, so there is no separate operator for it. [The context and allocators](memory.md) covers pointers and allocation.

## `using` and `#as`

All those `lexer.` prefixes add nothing. `using` on a parameter makes its members reachable directly: `next_token :: (using lexer: *Lexer)` reads `source` and `pos`. It also works on local variables (`using lexer;`), on enum values, and on struct members, where it makes the member's own members reachable from the outer struct.

Add `#as` to a `using` member and the outer struct also converts to the member's type. The tree has a node for a number and a node for an operator with two operands. Both start with a `Node` that holds the kind, so a `*Binary_Node` passes wherever a `*Node` is expected, and code that gets a `*Node` reads the kind and casts to the real type:

```jai
#import "Basic";

Node :: struct {
    kind: enum { NUMBER; BINARY; };
}

Number_Node :: struct {
    using #as base: Node;
    value: int;
}

Binary_Node :: struct {
    using #as base: Node;
    symbol: u8;
    left, right: *Node;
}

evaluate :: (node: *Node) -> int {
    if node.kind == .NUMBER return (cast(*Number_Node) node).value;

    using binary := cast(*Binary_Node) node;
    if symbol == #char "+" return evaluate(left) + evaluate(right);
    return evaluate(left) * evaluate(right);
}

main :: () {
    // 1 + 2 * 3, with the multiplication below the addition
    one := Number_Node.{ kind = .NUMBER, value = 1 };
    two := Number_Node.{ kind = .NUMBER, value = 2 };
    three := Number_Node.{ kind = .NUMBER, value = 3 };
    product := Binary_Node.{ kind = .BINARY, symbol = #char "*", left = *two, right = *three };
    sum := Binary_Node.{ kind = .BINARY, symbol = #char "+", left = *one, right = *product };

    print("%\n", evaluate(*sum)); // a *Binary_Node passes as a *Node
    print("% bytes and % bytes\n", size_of(Number_Node), size_of(Binary_Node));
}
```

`sum.kind` is the same as `sum.base.kind`. This gives the code reuse of a base class with no virtual calls and no hidden fields: the kind is an ordinary member, and the switch on it is ordinary code. Without `#as`, passing `*sum` as a `*Node` is an error, because `using` alone only changes how names are found, not which types convert.

## Enums and flags

An enum is a set of named integer values. Where the expected enum type is known, a value is written with a leading dot. `print` shows the name, `cast(int)` the number. Values count up from zero unless one is given (`POWER :: 10;` inside the enum), and `enum u8` picks the storage type.

`enum_flags` gives each value its own bit, for options that combine. A program could choose what to show for each input:

```jai
#import "Basic";

Operator :: enum u8 {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
}

Show :: enum_flags {
    TOKENS;
    TREE;
    RESULT;
}

main :: () {
    op: Operator = .MULTIPLY;
    print("% is % and takes % byte\n", op, cast(int) op, size_of(Operator));

    show := Show.RESULT | .TREE;
    print("%\n", show);
    if show & .TREE print("print the tree\n");
    show &= ~Show.TREE;
    print("now %\n", show);
}
```

A switch over an enum can be checked for completeness with `#complete` ([Switches, loops and `defer`](control-flow.md)).

## Unions

A token is a number with a value or an operator with an `Operator`, never both. A union stores one of its members at a time, all at the same address, so the token does not pay for both. A union does not record which member was written last, so it sits in a struct next to the kind that does. A `union` with no name inside a struct has its members reached directly:

```jai
#import "Basic";

Operator :: enum { ADD; SUBTRACT; MULTIPLY; DIVIDE; }

Token :: struct {
    kind: enum { NUMBER; OPERATOR; };
    union {
        value: int; // when kind is NUMBER
        op: Operator; // when kind is OPERATOR
    }
}

show :: (t: Token) {
    if t.kind == .NUMBER print("number %\n", t.value);
    else print("operator %\n", t.op);
}

main :: () {
    show(.{ kind = .NUMBER, value = 42 });
    show(.{ kind = .OPERATOR, op = .MULTIPLY });
    print("a Token takes % bytes\n", size_of(Token));
}
```

`#overlay(member)` puts one member on top of another in an ordinary struct, without a union around it. `jacket lint` flags reading a union member other than the one written last ([union_read](../reference/lint-rules.md)), and [Extensions/Variant](../extensions/variant.md) is a checked alternative.

## Distinct types

`#type,distinct T` makes a new type with `T`'s representation that does not mix with `T` or with other distinct types of it. A position in the source and a value being computed are both `int`, and adding one to the other is always a bug:

```jai compile_fail
#import "Basic";

Offset :: #type,distinct int;

main :: () {
    pos: Offset = 4;
    total := 10;
    print("%\n", total + pos);
}
```

A `cast(int)` converts on purpose. `#type,isa T` is the looser variant: a value of the new type converts to `T` on its own.

## calc so far

The program now reads the whole expression into a tree, then evaluates it. Parsing goes by precedence: `parse_expression` reads a first operand, then keeps taking operators whose precedence is at least `min_precedence`, and parses each right operand at a higher level. In `1 + 2 * 3` the `*` is taken while reading the right side of `+`, so it ends up below it. `peek_token` reads a token and puts the lexer back with a `defer`. Parentheses are tokens too:

```jai
#import "Basic";

Token_Kind :: enum {
    END;
    NUMBER;
    OPERATOR;
    LEFT_PAREN;
    RIGHT_PAREN;
    UNKNOWN;
}

Operator :: enum {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
    POWER;
}

Token :: struct {
    kind: Token_Kind;
    union {
        value: int; // when kind is NUMBER
        op: Operator; // when kind is OPERATOR
    }
}

Lexer :: struct {
    source: string;
    pos: int;
}

Node_Kind :: enum {
    NUMBER;
    BINARY;
}

Node :: struct {
    kind: Node_Kind;
}

Number_Node :: struct {
    using #as base: Node;
    value: int;
}

Binary_Node :: struct {
    using #as base: Node;
    op: Operator;
    left, right: *Node;
}

main :: () {
    for string.["1 + 2 * 3", "(1 + 2) * 3", "2 ^ 3 ^ 2", "100 / 10 / 5", "2 * (3 +"] {
        result, ok := calculate(it);
        if ok print("% = %\n", it, result);
        else print("%: not an expression\n", it);
    }
}

calculate :: (source: string) -> result: int, ok: bool {
    lexer := Lexer.{ source = source };
    tree := parse_expression(*lexer);
    if !tree || next_token(*lexer).kind != .END return 0, false;
    return evaluate(tree), true;
}

next_token :: (using lexer: *Lexer) -> Token {
    while pos < source.count && source[pos] == #char " " pos += 1;
    if pos == source.count return .{ kind = .END };

    c := source[pos];
    pos += 1;

    if c == {
        case #char "+"; return .{ kind = .OPERATOR, op = .ADD };
        case #char "-"; return .{ kind = .OPERATOR, op = .SUBTRACT };
        case #char "x"; #through;
        case #char "*"; return .{ kind = .OPERATOR, op = .MULTIPLY };
        case #char "/"; return .{ kind = .OPERATOR, op = .DIVIDE };
        case #char "^"; return .{ kind = .OPERATOR, op = .POWER };
        case #char "("; return .{ kind = .LEFT_PAREN };
        case #char ")"; return .{ kind = .RIGHT_PAREN };
    }

    if !is_digit(c) return .{ kind = .UNKNOWN };

    value := cast(int) (c - #char "0");
    while pos < source.count && is_digit(source[pos]) {
        value = value * 10 + (source[pos] - #char "0");
        pos += 1;
    }

    return .{ kind = .NUMBER, value = value };
}

// The next token, leaving the lexer where it was.
peek_token :: (lexer: *Lexer) -> Token {
    saved := lexer.pos;
    defer lexer.pos = saved;
    return next_token(lexer);
}

// Reads operators of at least `min_precedence`, so `*` binds tighter than `+`.
parse_expression :: (lexer: *Lexer, min_precedence := 1) -> *Node {
    left := parse_primary(lexer);
    if !left return null;

    while true {
        token := peek_token(lexer);
        if token.kind != .OPERATOR || precedence(token.op) < min_precedence break;
        next_token(lexer);

        // `^` groups to the right: 2 ^ 3 ^ 2 is 2 ^ 9.
        next_min := precedence(token.op) + ifx token.op == .POWER then 0 else 1;
        right := parse_expression(lexer, next_min);
        if !right return null;

        node := New(Binary_Node);
        node.kind = .BINARY;
        node.op = token.op;
        node.left = left;
        node.right = right;
        left = node;
    }

    return left;
}

parse_primary :: (lexer: *Lexer) -> *Node {
    token := next_token(lexer);

    if token.kind == .NUMBER {
        node := New(Number_Node);
        node.kind = .NUMBER;
        node.value = token.value;
        return node;
    }

    if token.kind == .LEFT_PAREN {
        inner := parse_expression(lexer);
        if !inner || next_token(lexer).kind != .RIGHT_PAREN return null;
        return inner;
    }

    return null;
}

precedence :: (op: Operator) -> int {
    if #complete op == {
        case .ADD; #through;
        case .SUBTRACT; return 1;
        case .MULTIPLY; #through;
        case .DIVIDE; return 2;
        case .POWER; return 3;
    }

    return 0;
}

evaluate :: (node: *Node) -> int {
    if #complete node.kind == {
        case .NUMBER;
            return (cast(*Number_Node) node).value;
        case .BINARY;
            binary := cast(*Binary_Node) node;
            return apply(binary.op, evaluate(binary.left), evaluate(binary.right));
    }

    return 0;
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

The program is now in three parts, tokenizing, parsing and evaluating, and the answers are right. Errors do not say where they happened: `2 * (3 +` is reported as "not an expression" with no location. `peek_token` tokenizes every token twice, and every node comes from `New` and is never freed. The next chapter keeps the tokens in an array, points into the source instead of copying it, and builds error messages that show the place.

The references have every detail: [structs](../language/structs.md), [using](../language/using.md), [enums](../language/enums.md) and [unions](../language/unions.md).
