#scope_module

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
    value: int;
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

// A copy of `value` in a new node, with its kind filled in.
make :: (value: $T/Node) -> *T {
    node := New(T);
    node.* = value;
    node.kind = T.KIND;
    return node;
}

Parser :: struct {
    tokens: [] Token;
    index: int;
    variables: [] Variable;
    error: string;
    error_at: Token;
}

peek :: (p: *Parser) -> Token {
    return p.tokens[p.index];
}

next :: (p: *Parser) -> Token {
    token := p.tokens[p.index];
    if token.kind != .END p.index += 1;
    return token;
}

// Records the first error, at the token about to be read.
fail :: (p: *Parser, message: string) -> *Node {
    if !p.error {
        p.error = message;
        p.error_at = peek(p);
    }
    return null;
}

parse_expression :: (p: *Parser, min_precedence := 1) -> *Node {
    left := parse_primary(p);
    if !left return null;

    while true {
        token := peek(p);
        if token.kind != .OPERATOR || precedence(token.op) < min_precedence break;
        next(p);

        next_min := precedence(token.op) + ifx token.op == .POWER then 0 else 1;
        right := parse_expression(p, next_min);
        if !right return null;

        left = make(Binary_Node.{ op = token.op, left = left, right = right });
    }

    return left;
}

parse_primary :: (p: *Parser) -> *Node {
    token := peek(p);

    if token.kind == {
        case .NUMBER;
            next(p);
            return number(token.value);

        case .NAME;
            if p.tokens[p.index + 1].kind == .LEFT_PAREN return parse_call(p);
            value, found := find(p.variables, token.text);
            if !found return fail(p, "unknown name");
            next(p);
            return number(value);

        case .LEFT_PAREN;
            next(p);
            inner := parse_expression(p);
            if !inner return null;
            if peek(p).kind != .RIGHT_PAREN return fail(p, "expected `)`");
            next(p);
            return inner;
    }

    return fail(p, "expected a number");
}

// name(argument, ...)
parse_call :: (p: *Parser) -> *Node {
    name := peek(p).text;
    function, found := find(FUNCTIONS, name);
    if !found return fail(p, "unknown function");
    next(p);
    next(p); // (

    args: [..] *Node;
    while true {
        arg := parse_expression(p);
        if !arg return null;
        array_add(*args, arg);
        if peek(p).kind != .COMMA break;
        next(p);
    }

    if peek(p).kind != .RIGHT_PAREN return fail(p, "expected `,` or `)`");
    next(p);

    return make(Call_Node.{ name = name, function = function, args = args });
}

number :: (value: int) -> *Node {
    return make(Number_Node.{ value = value });
}

// Shows the source with a `^` under the token the error is about.
format_error :: (source: string, at: Token, message: string) -> string {
    builder: String_Builder;
    column := at.text.data - source.data;

    print_to_builder(*builder, "  %\n  ", source);
    for 1..column append(*builder, " ");
    for 1..max(at.text.count, 1) append(*builder, "^");
    print_to_builder(*builder, " %", message);

    return builder_to_string(*builder);
}
