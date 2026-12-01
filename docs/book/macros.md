# Macros and custom iteration

calc's parser checks for failure after nearly every step. Each call to a parse procedure is followed by `if !node return null;`, and each expected token by a test of its kind, a `return fail(...)` and a `next`. A procedure can't factor that out, because a procedure cannot make its caller return. Printing a tree has the same shape of problem: every walk over the nodes repeats a switch on the kind to find the children.

A Jai macro is a procedure marked `#expand`. Each call inserts its body at the call site and checks it there, where it can read and declare the caller's variables, return from the caller and schedule the caller's `defer`s. Macros are also how `for` works over your own data structures, such as a node's children.

## Reaching into the caller

Inside a macro, a name written with a backtick in front refers to the caller's scope. `` `return `` returns from the procedure that called the macro. calc's `try` passes a node through, or returns null from its caller, and `expect` reads a token or fails its caller. Here they are on a parser for a digit in parentheses:

```jai
#import "Basic";

Parser :: struct {
    source: string;
    pos: int;
    error: string;
}

fail :: (p: *Parser, message: string) -> *int {
    if !p.error p.error = tprint("% at %", message, p.pos);
    return null;
}

// The value, or a return of null from the procedure that called try.
try :: (value: *int) -> *int #expand {
    if !value `return null;
    return value;
}

// Reads the character c, or fails the procedure that called expect.
expect :: (p: *Parser, c: u8, message: string) #expand {
    if p.pos >= p.source.count || p.source[p.pos] != c `return fail(p, message);
    p.pos += 1;
}

digit :: (p: *Parser) -> *int {
    if p.pos >= p.source.count || !is_digit(p.source[p.pos]) return fail(p, "expected a digit");
    value := New(int,, temp);
    value.* = p.source[p.pos] - #char "0";
    p.pos += 1;
    return value;
}

// (digit)
group :: (p: *Parser) -> *int {
    expect(p, #char "(", "expected `(`");
    inner := try(digit(p));
    expect(p, #char ")", "expected `)`");
    return inner;
}

main :: () {
    for string.["(7)", "(x)", "(7", "7"] {
        p := Parser.{ source = it };
        value := group(*p);
        if value print("% -> %\n", it, value.*);
        else print("% -> %\n", it, p.error);
    }
}
```

A plain procedure could record the error, but it could not make `group` return. Names without a backtick, such as `value` in `try` and `c` in `expect`, belong to the macro and cannot clash with the caller's.

`` `defer `` runs at the end of the caller's block rather than the macro's, so a macro can set something up and schedule its cleanup in one line. calc's trace can show where the parser is, with one line at the top of each procedure:

```jai
#import "Basic";

#add_context calc_trace: bool;

// Traces entering and leaving the procedure that calls it.
traced :: (label: string) #expand {
    if context.calc_trace print("> %\n", label);
    `defer if context.calc_trace print("< %\n", label);
}

parse_expression :: () {
    traced("expression");
    parse_primary();
    if context.calc_trace print("  ... more operators\n");
}

parse_primary :: () {
    traced("primary");
}

main :: () {
    parse_expression(,, calc_trace = true);
}
```

A backtick declaration, `` `name := value; ``, adds a variable to the caller's scope the same way.

## Code as an argument

`#code` turns a piece of syntax into a value of type `Code` without running it. A macro that takes a `Code` parameter inserts it with `#insert`, wherever and as often as it likes. The inserted code is compiled in the caller's scope, so it sees the caller's variables. calc's main loop runs each expression with temporary storage and resets it after; a macro can own that pattern:

```jai
#import "Basic";

// Runs body with temporary storage as the allocator, then frees what it allocated.
scratch :: (body: Code) #expand {
    push_allocator(temp);
    #insert body;
    reset_temporary_storage();
}

main :: () {
    for string.["1 + 1", "2 * 3"] {
        scratch(#code {
            message := sprint("evaluating %", it); // allocated with temp
            print("%\n", message);
        });
    }
}
```

`it` inside the code is the caller's loop variable. A `Code` value can also be read and rewritten by compile-time code through the `Compiler` module, and `#insert` accepts a string as well ([Running code while compiling](compile-time.md)).

## for over your own types

`for x: value` looks for a macro named `for_expansion` whose first parameter takes the type of `value`. It receives the value (or a pointer to it), the loop body as `Code`, and flags such as whether the loop was written `for *` or `for <`. The macro declares `it` and `it_index` in the caller with backticks and inserts the body for each element. calc's expansion takes a `*Node` and walks its operands, whatever the kind:

```jai
#import "Basic";

Node :: struct {
    kind: enum { NUMBER; BINARY; CALL; };
    value: int; // NUMBER
    left, right: *Node; // BINARY
    args: [] *Node; // CALL
}

for_expansion :: (node: *Node, body: Code, flags: For_Flags) #expand {
    pair: [2] *Node;
    children: [] *Node;

    if node.kind == {
        case .BINARY;
            pair = .[node.left, node.right];
            children = pair;
        case .CALL;
            children = node.args;
    }

    for child, index: children {
        `it := child;
        `it_index := index;
        #insert body;
    }
}

count :: (node: *Node) -> int {
    total := 1;
    for node total += count(it);
    return total;
}

main :: () {
    one := Node.{ kind = .NUMBER, value = 1 };
    two := Node.{ kind = .NUMBER, value = 2 };
    sum := Node.{ kind = .BINARY, left = *one, right = *two };
    args := *Node.[*sum, *two];
    call := Node.{ kind = .CALL, args = args };

    for child, index: *call print("argument %: %\n", index, child.kind);
    print("% nodes\n", count(*call));

    for *sum {
        if it.value == 1 continue;
        print("first operand that is not 1: %\n", it.value);
    }
}
```

`break` and `continue` in the body act on the macro's own loop. Naming the loop variables (`for child, index: node`) works as it does for arrays, and a second macro with another name, used as `for :name node`, walks the same type a different way.

The loop compiles to the `for` the macro wrote, with the body pasted in: there is no iterator object, no closure and no call per element. The standard library's [Soa](../../stdlib/Soa) module uses a `for_expansion` to loop over a structure of arrays as if it were an array of structs.

## calc so far

The parser uses `try` and `expect`, which removes every hand-written null check from it. `calculate` is split into `parse` and `evaluate`, so a tree can be printed, and `print_tree` walks a tree with `for child: node`:

```jai
#import "Basic";

#add_context calc_trace: bool;

SHOW_TOKENS :: false;

// Checked while compiling: a change that breaks one of these stops the build.
#assert #run calculate("1 + 2 * 3", .[]) == 7;
#assert #run calculate("2 ^ 3 ^ 2", .[]) == 512;
#assert #run calculate("max(1, 5, 2) - abs(0 - 3)", .[]) == 2;

Token_Kind :: enum {
    END;
    NUMBER;
    NAME;
    OPERATOR;
    LEFT_PAREN;
    RIGHT_PAREN;
    COMMA;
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
    text: string; // points into the source
    union {
        value: int;
        op: Operator;
    }
}

// One entry of a table looked up by name.
Named :: struct(T: Type) {
    name: string;
    value: T;
}

Builtin :: #type (args: [] int) -> int;

Variable :: Named(int);
Function :: Named(Builtin);

// Each name needs a procedure builtin_<name>.
FUNCTION_NAMES :: string.["max", "min", "abs"];

function_table :: () -> string {
    builder: String_Builder;
    append(*builder, "FUNCTIONS :: Function.[\n");
    for FUNCTION_NAMES print_to_builder(*builder, "    .{ \"%1\", builtin_%1 },\n", it);
    append(*builder, "];\n");
    return builder_to_string(*builder);
}

#insert #run function_table();

find :: (table: [] Named($T), name: string) -> value: T, found: bool {
    for table if it.name == name return it.value, true;
    return .{}, false;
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

main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];

    for string.["max(width, height) - min(width, height)", "abs(3 - width) * 2", "max()", "sqrt(4)"] {
        result, error := calculate(it, variables,, temp);
        if error print("%:\n%\n", it, error);
        else print("% = %\n", it, result);
        reset_temporary_storage();
    }

    tree := parse("2 * max(1, height - 1, 3)", variables,, temp);
    print_tree(tree);
}

calculate :: (source: string, variables: [] Variable) -> result: int, error: string {
    tree, error := parse(source, variables);
    if error return 0, error;
    return evaluate(tree), "";
}

parse :: (source: string, variables: [] Variable) -> tree: *Node, error: string {
    tokens := tokenize(source);
    defer array_free(tokens);

    #if SHOW_TOKENS {
        for tokens print("% `%`\n", it.kind, it.text);
    }

    parser := Parser.{ tokens = tokens, variables = variables };
    tree := parse_expression(*parser);
    if tree && peek(*parser).kind != .END fail(*parser, "expected an operator");
    if parser.error return null, format_error(source, parser.error_at, parser.error);
    return tree, "";
}

// Splits the source into tokens. The last one is always END.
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
            value, _, rest := string_to_int(string.{ source.count - pos, source.data + pos });
            token.value = value;
            pos = source.count - rest.count;
        } else if is_alpha(source[pos]) {
            token.kind = .NAME;
            while pos < source.count && (is_alnum(source[pos]) || source[pos] == #char "_") pos += 1;
        } else {
            c := source[pos];
            pos += 1;
            if c == {
                case #char "+"; token = .{ kind = .OPERATOR, op = .ADD };
                case #char "-"; token = .{ kind = .OPERATOR, op = .SUBTRACT };
                case #char "*"; token = .{ kind = .OPERATOR, op = .MULTIPLY };
                case #char "/"; token = .{ kind = .OPERATOR, op = .DIVIDE };
                case #char "^"; token = .{ kind = .OPERATOR, op = .POWER };
                case #char "("; token.kind = .LEFT_PAREN;
                case #char ")"; token.kind = .RIGHT_PAREN;
                case #char ","; token.kind = .COMMA;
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

// Records the first error, at the token about to be read.
fail :: (p: *Parser, message: string) -> *Node {
    if !p.error {
        p.error = message;
        p.error_at = peek(p);
    }
    return null;
}

// The node, or a return of null from the procedure that called try.
try :: (node: *Node) -> *Node #expand {
    if !node `return null;
    return node;
}

// Reads a token of the given kind, or fails the procedure that called expect.
expect :: (p: *Parser, kind: Token_Kind, message: string) #expand {
    if peek(p).kind != kind `return fail(p, message);
    next(p);
}

parse_expression :: (p: *Parser, min_precedence := 1) -> *Node {
    left := try(parse_primary(p));

    while true {
        token := peek(p);
        if token.kind != .OPERATOR || precedence(token.op) < min_precedence break;
        next(p);

        next_min := precedence(token.op) + ifx token.op == .POWER then 0 else 1;
        right := try(parse_expression(p, next_min));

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
            inner := try(parse_expression(p));
            expect(p, .RIGHT_PAREN, "expected `)`");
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
    expect(p, .LEFT_PAREN, "expected `(`");

    args: [..] *Node;
    while true {
        array_add(*args, try(parse_expression(p)));
        if peek(p).kind != .COMMA break;
        next(p);
    }

    expect(p, .RIGHT_PAREN, "expected `,` or `)`");

    return make(Call_Node.{ name = name, function = function, args = args });
}

number :: (value: int) -> *Node {
    return make(Number_Node.{ value = value });
}

// Lets `for child: node` walk the operands of any node.
for_expansion :: (node: *Node, body: Code, flags: For_Flags) #expand {
    pair: [2] *Node;
    children: [] *Node;

    if node.kind == {
        case .BINARY;
            binary := cast(*Binary_Node) node;
            pair = .[binary.left, binary.right];
            children = pair;
        case .CALL;
            children = (cast(*Call_Node) node).args;
    }

    for child, index: children {
        `it := child;
        `it_index := index;
        #insert body;
    }
}

print_tree :: (node: *Node, depth := 0) {
    for 1..depth print("  ");

    if #complete node.kind == {
        case .NUMBER; print("%\n", (cast(*Number_Node) node).value);
        case .BINARY; print("%\n", (cast(*Binary_Node) node).op);
        case .CALL; print("%()\n", (cast(*Call_Node) node).name);
    }

    for child: node print_tree(child, depth + 1);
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
            left := evaluate(binary.left);
            right := evaluate(binary.right);
            result := apply(binary.op, left, right);
            if context.calc_trace print("  % % % -> %\n", left, binary.op, right, result);
            return result;
        case .CALL;
            call := cast(*Call_Node) node;
            values := NewArray(call.args.count, int);
            for call.args values[it_index] = evaluate(it);
            return call.function(values);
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

builtin_max :: (args: [] int) -> int {
    best := args[0];
    for args if it > best best = it;
    return best;
}

builtin_min :: (args: [] int) -> int {
    best := args[0];
    for args if it < best best = it;
    return best;
}

builtin_abs :: (args: [] int) -> int {
    return ifx args[0] < 0 then -args[0] else args[0];
}
```

`print_tree` still has a hand-written case for each kind, which shows the one member it picked and nothing else. A new node type needs a new case, and a new member is never shown until someone adds it. The next chapter has the compiler write the printer from the node types themselves.

The [macros reference](../language/macros-and-custom-iteration.md) lists the remaining rules, such as which names a backtick can reach and how expansions forward to each other.
