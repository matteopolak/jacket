# Polymorphism

calc is getting functions: `max(width, height)`, `min`, `abs`. A function is looked up by name, like a variable, so the parser needs a second table and a second copy of the lookup loop that `parse_primary` has for variables. A call is also a third kind of node, and each kind already repeats the same steps: `New`, set the kind, fill in the members. Both are the same code for different types, and Jai writes such code once.

A `$` marks a parameter whose value the compiler fixes at each call, and the compiler writes a copy of the procedure for each set of values it sees. There is no separate trait or concept language: constraints are a base struct to match, or Jai code that runs while compiling.

## Polymorphic procedures

A `$` before a name in a parameter list declares a type variable. `$T` takes its value from the argument, and every other `T` in the header must then match. One `find` serves both tables, because all it needs from an entry is a `name`:

```jai
#import "Basic";

Variable :: struct {
    name: string;
    value: int;
}

Function :: struct {
    name: string;
    arguments: int;
}

find :: (table: [] $T, name: string) -> entry: T, found: bool {
    for table if it.name == name return it, true;
    return .{}, false;
}

main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    functions := Function.[.{ "max", 2 }, .{ "abs", 1 }];

    print("%\n", find(variables, "height"));
    print("%\n", find(functions, "abs"));
    _, found := find(functions, "sqrt");
    print("sqrt found: %\n", found);
}
```

Each call makes its own copy of `find`, called a polymorph: one where `T` is `Variable`, one for `Function`. Each copy is checked and compiled like hand-written code, so there is no cost at run time for the generality.

A type the body does not work for fails to compile, at the line that does not fit:

```jai compile_fail
#import "Basic";

find :: (table: [] $T, name: string) -> entry: T, found: bool {
    for table if it.name == name return it, true;
    return .{}, false;
}

main :: () {
    print("%\n", find(int.[1, 2, 3], "two"));
}
```

## Constraints

The error above points inside `find`, at `it.name`. `#modify` runs before a polymorph is made and can reject a type with a message of its own, at the call. It is ordinary Jai that returns whether the type is accepted:

```jai compile_fail
#import "Basic";

find :: (table: [] $T, name: string) -> entry: T, found: bool
#modify {
    info := cast(*Type_Info) T;
    if info.type != .STRUCT return false, "find needs a struct with a `name`";
    for (cast(*Type_Info_Struct) info).members if it.name == "name" return true;
    return false, "find needs a struct with a `name`";
}

{
    for table if it.name == name return it, true;
    return .{}, false;
}

main :: () {
    print("%\n", find(int.[1, 2, 3], "two"));
}
```

The `Type_Info` it reads is how a program looks at types, the subject of [Type info and generated code](type-info.md).

## Polymorphic structs

A struct can take parameters too, which states the constraint in the type instead of checking it. A `Named(T)` is a name with a value of any type, so calc's variables are `Named(int)`, its functions are `Named(Builtin)`, and `find` takes a `[] Named($T)` and returns the `T`:

```jai
#import "Basic";

Named :: struct(T: Type) {
    name: string;
    value: T;
}

Builtin :: #type (args: [] int) -> int;

find :: (table: [] Named($T), name: string) -> value: T, found: bool {
    for table if it.name == name return it.value, true;
    return .{}, false;
}

builtin_abs :: (args: [] int) -> int {
    return ifx args[0] < 0 then -args[0] else args[0];
}

main :: () {
    variables := Named(int).[.{ "width", 12 }, .{ "height", 5 }];
    functions := Named(Builtin).[.{ "abs", builtin_abs }];

    width := find(variables, "width");
    abs := find(functions, "abs");
    print("abs(3 - width) = %\n", abs(.[3 - width]));
}
```

`Named(int)` is a type of its own, made from the struct with that parameter. A table of anything without the `Named` shape cannot be passed at all.

## Types as values

A type is a value of type `Type`. A parameter `$T: Type` takes a type itself, which is how `New(Number_Node)` knows what to make. A struct can hold constants as well as members, so each node type can say which kind it is, and one procedure makes any node:

```jai
#import "Basic";

Node_Kind :: enum { NUMBER; BINARY; }

Node :: struct {
    kind: Node_Kind;
}

Number_Node :: struct {
    KIND :: Node_Kind.NUMBER; // a constant: takes no space in a node
    using #as base: Node;
    value: int;
}

new_node :: ($T: Type) -> *T {
    node := New(T);
    node.kind = T.KIND;
    return node;
}

main :: () {
    node := new_node(Number_Node);
    node.value = 7;
    print("% (% bytes)\n", node.*, size_of(Number_Node));
}
```

`$` also works on values that must be known while compiling. `$N: int` makes a constant parameter, and a fixed array's size can depend on it.

## Restricting to a base struct

`$T/Node` accepts `Node` or any struct that has a `Node` as an `#as` member ([Structs, enums and unions](structs-and-enums.md)). Inside the procedure the members of `Node` are available, and `T` is still the caller's own type, so the procedure can return it. calc's `make` takes a whole node as a struct literal and returns a pointer to a copy, so building a node is one expression:

```jai
#import "Basic";

Node_Kind :: enum { NUMBER; BINARY; }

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
    symbol: u8;
    left, right: *Node;
}

make :: (value: $T/Node) -> *T {
    node := New(T);
    node.* = value;
    node.kind = T.KIND;
    return node;
}

main :: () {
    sum := make(Binary_Node.{ symbol = #char "+", left = make(Number_Node.{ value = 1 }), right = make(Number_Node.{ value = 2 }) });
    print("a % with kind %\n", type_of(sum), sum.kind);
}
```

A type that does not match makes this overload not apply, so `make(Variable.{ ... })` is an error, and another overload of `make` could take it instead.

## Baking a value

`$$x` is a parameter that becomes a compile-time constant when the caller passes a constant, and stays an ordinary parameter otherwise. `is_constant` tells the body which case it is in, so one procedure can have a fast path for known values:

```jai
#import "Basic";

power :: (base: int, $$exponent: int) -> int {
    #if is_constant(exponent) && exponent == 2 {
        return base * base;
    } else {
        result := 1;
        for 1..exponent result *= base;
        return result;
    }
}

main :: () {
    n := 10;
    print("% %\n", power(7, 2), power(2, n));
}
```

`#bake_arguments` goes the other way: it makes a new procedure from an existing one with some arguments fixed. Unlike a default, the baked parameters are gone from the new procedure:

```jai
#import "Basic";

limit :: (x: int, low: int, high: int) -> int {
    if x < low return low;
    if x > high return high;
    return x;
}

percent :: #bake_arguments limit(low = 0, high = 100);

main :: () {
    print("% % %\n", percent(-5), percent(42), percent(300));
}
```

The target must be a single procedure, not an overloaded name, or a polymorphic struct; baking a struct gives a struct with fewer parameters.

## calc so far

Variables and functions are both `Named` tables searched by one `find`. `FUNCTIONS` is a constant table of procedures. A name followed by `(` is a call, parsed into a `Call_Node` with its arguments, and every node is built with `make`:

```jai
#import "Basic";

#add_context calc_trace: bool;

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

FUNCTIONS :: Function.[
    .{ "max", builtin_max },
    .{ "min", builtin_min },
    .{ "abs", builtin_abs },
];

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

    result := calculate("2 * max(1, 4, 3)", variables,, allocator = temp, calc_trace = true);
    print("= %\n", result);
}

calculate :: (source: string, variables: [] Variable) -> result: int, error: string {
    tokens := tokenize(source);
    defer array_free(tokens);

    parser := Parser.{ tokens = tokens, variables = variables };
    tree := parse_expression(*parser);
    if tree && peek(*parser).kind != .END fail(*parser, "expected an operator");
    if parser.error return 0, format_error(source, parser.error_at, parser.error);

    return evaluate(tree), "";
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

Every function is written twice: once as a procedure, `builtin_max`, and once as a row of `FUNCTIONS`. Forgetting the row leaves a function that is never found. And calc's behaviour is checked only by reading what `main` prints. The next chapter has the compiler check both, by running calc while it compiles.

The [polymorphism reference](../language/polymorphism.md) covers the details: how arguments are matched, `$T/.[A, B]` lists of allowed types, and what a `#modify` block may change.
