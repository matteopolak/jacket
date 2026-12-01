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
