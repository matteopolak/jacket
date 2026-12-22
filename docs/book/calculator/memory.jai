#import "Basic";
#import "Math";
#import "String";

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
    NAME;
    HISTORY;
    OPERATOR;
    LEFT_PAREN;
    RIGHT_PAREN;
    UNKNOWN;
}

Token :: struct {
    kind: Token_Kind;
    union {
        value: float64; // when kind is NUMBER or HISTORY
        op: Operator; // when kind is OPERATOR
    }
    text: string; // a view into the input line
}

Variable :: struct {
    name: string;
    value: float64;
}

Parser :: struct {
    tokens: [] Token;
    index: int;
    variables: [] Variable;
    history: [] float64;
    error: string;
    error_at: Token;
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

// Set for one call with `,, calc_trace = true`.
#add_context calc_trace: bool;

INPUT :: #string END
2 + 3 * 4
10 / 4
$1 - $2
width * 2.5
2 * (3 +
depth + 1
END

main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    history: [..] float64;

    defer array_free(history);

    for split(trim(INPUT), "\n") {
        // Everything one line allocates comes from temporary storage.
        value, error := calculate(it, variables, history,, allocator = temp);

        if error {
            print("%\n", error);
        } else {
            array_add(*history, value);
            print("$% = %\n", history.count, value);
        }

        reset_temporary_storage();
    }

    value, error := calculate("($1 + $2) / 3", variables, history,, allocator = temp, calc_trace = true);

    print("= %\n", value);

    print("history, newest first:\n");
    for < history print("  $% = %\n", it_index + 1, it);
}

calculate :: (source: string, variables: [] Variable, history: [] float64) -> value: float64, error: string {
    tokens := tokenize(source);

    parser := Parser.{ tokens = tokens, variables = variables, history = history };
    tree := read_sum(*parser);

    if tree && peek(*parser).kind != .END fail(*parser, "expected an operator");
    if parser.error return 0, format_error(source, parser.error_at, parser.error);

    if context.calc_trace {
        print_node(tree);
        print("\n");
    }

    return evaluate(tree), "";
}

// Splits a line into tokens. The last one is always END.
tokenize :: (source: string) -> [..] Token {
    tokens: [..] Token;
    pos := 0;

    while true {
        while pos < source.count && source[pos] == #char " " pos += 1;

        token: Token;
        start := pos;

        if pos == source.count {
            token.kind = .END;
        } else if is_digit(source[pos]) {
            token.kind = .NUMBER;
            value, _, rest := string_to_float64(advance(source, pos));
            token.value = value;
            pos = source.count - rest.count;
        } else if is_alpha(source[pos]) {
            token.kind = .NAME;
            while pos < source.count && is_alnum(source[pos]) pos += 1;
        } else if source[pos] == #char "$" {
            token.kind = .HISTORY;
            number, found, rest := string_to_int(advance(source, pos + 1));
            if found {
                token.value = xx number;
                pos = source.count - rest.count;
            } else {
                token.kind = .UNKNOWN;
                pos += 1;
            }
        } else {
            c := source[pos];

            pos += 1;

            if c == {
                case #char "+"; token = .{ kind = .OPERATOR, op = .ADD };
                case #char "-"; token = .{ kind = .OPERATOR, op = .SUBTRACT };
                case #char "x"; #through;
                case #char "*"; token = .{ kind = .OPERATOR, op = .MULTIPLY };
                case #char "/"; token = .{ kind = .OPERATOR, op = .DIVIDE };
                case #char "^"; token = .{ kind = .OPERATOR, op = .POWER };
                case #char "("; token.kind = .LEFT_PAREN;
                case #char ")"; token.kind = .RIGHT_PAREN;
                case; token.kind = .UNKNOWN;
            }
        }

        token.text = string.{ pos - start, source.data + start };
        array_add(*tokens, token);
        if token.kind == .END break;
    }

    return tokens;
}

peek :: (p: *Parser) -> Token {
    return p.tokens[p.index];
}

next :: (p: *Parser) -> Token {
    token := p.tokens[p.index];
    if token.kind != .END p.index += 1;
    return token;
}

// Records the first thing that went wrong and returns null.
fail :: (p: *Parser, message: string) -> *Node {
    if !p.error {
        p.error = message;
        p.error_at = peek(p);
    }

    return null;
}

Reader :: #type (p: *Parser) -> *Node;

read_sum :: (p: *Parser) -> *Node {
    return read_chain(p, .[.ADD, .SUBTRACT], read_product);
}

read_product :: (p: *Parser) -> *Node {
    return read_chain(p, .[.MULTIPLY, .DIVIDE], read_power);
}

read_chain :: (p: *Parser, operators: [] Operator, read_operand: Reader) -> *Node {
    left := read_operand(p);

    while left {
        token := peek(p);
        if token.kind != .OPERATOR || !array_find(operators, token.op) break;

        next(p);
        right := read_operand(p);
        if !right return null;

        left = binary(token.op, left, right);
    }

    return left;
}

read_power :: (p: *Parser) -> *Node {
    left := read_value(p);
    if !left return null;

    token := peek(p);
    if token.kind != .OPERATOR || token.op != .POWER return left;

    next(p);
    right := read_power(p);
    if !right return null;

    return binary(.POWER, left, right);
}

read_value :: (p: *Parser) -> *Node {
    token := peek(p);

    if token.kind == {
        case .NUMBER;
            next(p);
            return number(token.value);

        case .NAME;
            for p.variables {
                if it.name == token.text {
                    next(p);
                    return number(it.value);
                }
            }

            return fail(p, "unknown name");

        case .HISTORY;
            index := cast(int) token.value;
            if index < 1 || index > p.history.count return fail(p, "no result with that number");

            next(p);

            return number(p.history[index - 1]);

        case .LEFT_PAREN;
            next(p);
            inner := read_sum(p);
            if !inner return null;
            if peek(p).kind != .RIGHT_PAREN return fail(p, "expected `)`");

            next(p);

            return inner;

        case;
            return fail(p, "expected a number");
    }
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

evaluate :: (node: *Node) -> float64 {
    if #complete node.kind == {
        case .NUMBER;
            return (cast(*Number_Node) node).value;

        case .BINARY;
            using pair := cast(*Binary_Node) node;
            a := evaluate(left);
            b := evaluate(right);
            result := apply(op, a, b);

            if context.calc_trace print("  % % % -> %\n", a, symbol(op), b, result);

            return result;
    }

    return 0;
}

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

// The input with a `^` under the token the error is about.
format_error :: (source: string, at: Token, message: string) -> string {
    builder: String_Builder;
    column := at.text.data - source.data;

    print_to_builder(*builder, "  %\n  ", source);
    for 1..column append(*builder, " ");
    for 1..max(at.text.count, 1) append(*builder, "^");

    print_to_builder(*builder, " %", message);

    return builder_to_string(*builder);
}
