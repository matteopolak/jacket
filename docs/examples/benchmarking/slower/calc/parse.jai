#scope_module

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
    CALL;
}

Node :: struct {
    kind: Node_Kind;
}

Number_Node :: struct {
    KIND :: Node_Kind.NUMBER;
    using #as base: Node;
    value: float64;
}

Binary_Node :: struct {
    KIND :: Node_Kind.BINARY;
    using #as base: Node;
    op: Operator;
    left, right: *Node;
}

Call_Node :: struct {
    KIND :: Node_Kind.CALL;
    using #as base: Node;
    name: string;
    function: Builtin;
    args: [] *Node;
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

        left = make(Binary_Node.{ op = token.op, left = left, right = right });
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

    return make(Binary_Node.{ op = .POWER, left = left, right = right });
}

read_value :: (p: *Parser) -> *Node {
    token := peek(p);

    if token.kind == {
        case .NUMBER;
            next(p);
            return make(Number_Node.{ value = token.value });

        case .NAME;
            if p.tokens[p.index + 1].kind == .LEFT_PAREN return read_call(p);

            value, found := find(p.variables, token.text);
            if !found return fail(p, "unknown name");

            next(p);
            return make(Number_Node.{ value = value });

        case .HISTORY;
            index := cast(int) token.value;
            if index < 1 || index > p.history.count return fail(p, "no result with that number");

            next(p);
            return make(Number_Node.{ value = p.history[index - 1] });

        case .LEFT_PAREN;
            next(p);
            inner := try(read_sum(p));
            expect(p, .RIGHT_PAREN, "expected `)`");

            return inner;

        case;
            return fail(p, "expected a number");
    }
}

// Takes a token of the given kind, or makes the calling procedure fail.
expect :: (p: *Parser, kind: Token_Kind, message: string) #expand {
    if peek(p).kind != kind return,invoker fail(p, message);
    next(p);
}

// The node, or a `return null` from the calling procedure.
try :: (node: *Node) -> *Node #expand {
    if !node return,invoker null;
    return node;
}

// name(argument, ...)
read_call :: (p: *Parser) -> *Node {
    name := next(p).text;
    function, found := find(FUNCTIONS, name);
    if !found return fail(p, "unknown function");

    expect(p, .LEFT_PAREN, "expected `(`");

    args: [..] *Node;

    while true {
        array_add(*args, try(read_sum(p)));
        if peek(p).kind != .COMMA break;

        next(p);
    }

    expect(p, .RIGHT_PAREN, "expected `,` or `)`");

    return make(Call_Node.{ name = name, function = function, args = args });
}

find :: (table: [] Named($T), name: string) -> value: T, found: bool {
    for table if to_lower_copy(it.name,, temp) == to_lower_copy(name,, temp) return it.value, true;
    return .{}, false;
}

// Copies `value` into a new node and fills in its kind.
make :: (value: $T/Node) -> *Node {
    node := New(T);
    node.* = value;
    node.kind = T.KIND;
    return node;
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
