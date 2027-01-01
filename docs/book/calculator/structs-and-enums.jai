#import "Basic";
#import "Math";

Operator :: enum u8 {
    ADD;
    SUBTRACT;
    MULTIPLY;
    DIVIDE;
    POWER;
}

Token_Kind :: enum {
    END;
    NUMBER;
    OPERATOR;
    LEFT_PAREN;
    RIGHT_PAREN;
    UNKNOWN;
}

Token :: struct {
    kind: Token_Kind;
    union {
        value: float64; // when kind is NUMBER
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
    value: float64;
}

Binary_Node :: struct {
    using #as base: Node;
    op: Operator;
    left, right: *Node;
}

Show :: enum_flags {
    TREE;
    STEPS;
}

main :: () {
    for string.["2 + 3 * 4", "10 / 4", "6 x 7", "2 ^ 3 ^ 2", "2 *"] {
        value, ok := calculate(it);
        if ok print("% = %\n", it, value);
        else print("%: not an expression\n", it);
    }

    value, ok := calculate("(8 - 2) / 3 + 1", .TREE | .STEPS);
    if ok print("= %\n", value);
}

calculate :: (source: string, show: Show = 0) -> value: float64, ok: bool #must {
    lexer := Lexer.{ source = source };
    tree := read_sum(*lexer);

    if !tree || next_token(*lexer).kind != .END return 0, false;

    if show & .TREE {
        print_node(tree);
        print("\n");
    }

    return evaluate(tree, show), true;
}

next_token :: (lexer: *Lexer) -> Token {
    using lexer;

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

    value := cast(float64) (c - #char "0");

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

Reader :: #type (lexer: *Lexer) -> *Node;

read_sum :: (lexer: *Lexer) -> *Node {
    return read_chain(lexer, .[.ADD, .SUBTRACT], read_product);
}

read_product :: (lexer: *Lexer) -> *Node {
    return read_chain(lexer, .[.MULTIPLY, .DIVIDE], read_power);
}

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

read_power :: (lexer: *Lexer) -> *Node {
    left := read_value(lexer);
    if !left return null;

    token := peek_token(lexer);
    if token.kind != .OPERATOR || token.op != .POWER return left;

    next_token(lexer);
    right := read_power(lexer);
    if !right return null;

    return binary(.POWER, left, right);
}

read_value :: (lexer: *Lexer) -> *Node {
    token := next_token(lexer);

    if token.kind == .NUMBER return number(token.value);

    if token.kind == .LEFT_PAREN {
        inner := read_sum(lexer);
        if !inner || next_token(lexer).kind != .RIGHT_PAREN return null;
        return inner;
    }

    return null;
}

number :: (value: float64) -> *Node {
    node := New(Number_Node);
    node.kind = .NUMBER;
    node.value = value;
    return node;
}

binary :: (op: Operator, left: *Node, right: *Node) -> *Node {
    node := New(Binary_Node);
    node.kind = .BINARY;
    node.op = op;
    node.left = left;
    node.right = right;

    return node;
}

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

// Writes a tree back out with parentheses around every operation.
print_node :: (node: *Node) {
    if #complete node.kind == {
        case .NUMBER;
            print("%", (cast(*Number_Node) node).value);

        case .BINARY;
            pair := cast(*Binary_Node) node;

            print("(");
            print_node(pair.left);
            print(" % ", symbol(pair.op));
            print_node(pair.right);
            print(")");
    }
}

symbol :: (op: Operator) -> string {
    if #complete op == {
        case .ADD; return "+";
        case .SUBTRACT; return "-";
        case .MULTIPLY; return "*";
        case .DIVIDE; return "/";
        case .POWER; return "^";
    }

    return "?";
}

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
