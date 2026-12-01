# Running code while compiling

calc has no tests: the only check that `1 + 2 * 3` is 7 is reading what `main` prints, so a change that breaks precedence ships unless someone looks. And `FUNCTIONS` repeats every builtin's name next to the procedure it names. The Jai compiler can run any Jai code while it compiles, calc included. This chapter uses that to check calc's answers before the program exists, and to write the function table from a list of names.

There is no separate macro language, restricted compile-time subset or build-script language: the procedures you call at run time can also compute a table, check an assumption or write new declarations. The directives that do it are `#run`, `#assert`, `#if` and `#insert`.

## `#run`

`#run` runs an expression during compilation and puts the result into the program as a constant:

```jai
#import "Basic";

power :: (base: int, exponent: int) -> int {
    result := 1;
    for 1..exponent result *= base;
    return result;
}

KILOBYTE :: #run power(2, 10);

POWERS_OF_TEN :: #run -> [5] int {
    table: [5] int;
    for *table it.* = power(10, it_index);
    return table;
};

main :: () {
    print("2 ^ 10 is %\n", KILOBYTE);
    print("powers of ten: %\n", POWERS_OF_TEN);
}
```

`power` is a normal procedure, and `main` could call it too. When `#run` calls it, the compiler runs it in its interpreter and stores the number, so the finished program contains `1024` and no loop. The `-> [5] int { ... }` form is a procedure written in place, for a value that takes a few lines to compute.

A `#run` can print. That output appears while compiling, before the program runs:

```jai
#import "Basic";

#run print("this prints while compiling\n");

main :: () {
    print("this prints when the program runs\n");
}
```

Nothing limits `#run` to small helpers. `#run calculate("6 * 7", .[])` tokenizes, parses and evaluates while compiling, with the same allocator, arrays and strings it uses at run time.

## Checking assumptions

`#assert` stops the build when a condition known at compile time is false. With `#run` in the condition, it runs code and checks the result. Here someone rewrote the `POWER` case of `apply` and started the loop at 0:

```jai compile_fail
#import "Basic";

Operator :: enum { ADD; MULTIPLY; POWER; }

apply :: (op: Operator, a: int, b: int) -> int {
    if #complete op == {
        case .ADD; return a + b;
        case .MULTIPLY; return a * b;
        case .POWER;
            result := 1;
            for 0..b result *= a;
            return result;
    }

    return 0;
}

#assert #run apply(.ADD, 2, 3) == 5;
#assert #run apply(.POWER, 2, 10) == 1024, "2 ^ 10 should be 1024";

main :: () {
    print("%\n", apply(.POWER, 2, 10));
}
```

The build stops at the assertion, and no program with the bug is written. Change `0..b` to `1..b` and it builds. calc gets a line like this for each expression whose answer is known, which makes them tests that run on every build.

`#assert` also suits facts other code depends on, such as `#assert size_of(Token) == 32;` for a struct written to a file.

## Choosing code with `#if`

`#if` takes a constant condition, keeps one branch and drops the other before type checking. The dropped branch may name procedures that do not exist for this target, so `#if OS == .WINDOWS` is how code picks a system API. Unlike a runtime `if`, `#if` does not open a scope: a declaration in the kept branch is declared in the surrounding scope, at file level too:

```jai
#import "Basic";

#if OS == .WASM {
    PLATFORM :: "a WebAssembly runtime";
    NEWLINE :: "\n";
} else #if OS == .WINDOWS {
    PLATFORM :: "Windows";
    NEWLINE :: "\r\n";
} else {
    PLATFORM :: "a Unix-like system";
    NEWLINE :: "\n";
}

main :: () {
    print("calc running on %%", PLATFORM, NEWLINE);
}
```

Examples in this book run in your browser as WebAssembly, so the first branch is the one compiled here. `OS` and `CPU` describe the target; a build for another machine ([Other targets](other-targets.md)) compiles the branch for that machine. Any constant works as a condition, including one a `#run` computed and the module parameters of [Files and modules](modules.md). calc's `SHOW_TOKENS` is one.

## Writing code with `#insert`

`#insert` takes a string or a piece of code and compiles it as if you had typed it in that place. Together with `#run` it lets a procedure write declarations. calc's function table comes from a list of names, each of which needs a procedure `builtin_<name>`:

```jai
#import "Basic";

FUNCTION_NAMES :: string.["double", "negate"];

function_table :: () -> string {
    builder: String_Builder;
    append(*builder, "FUNCTIONS :: Function.[\n");
    for FUNCTION_NAMES print_to_builder(*builder, "    .{ \"%1\", builtin_%1 },\n", it);
    append(*builder, "];\n");
    return builder_to_string(*builder);
}

#insert #run function_table();

Function :: struct {
    name: string;
    call: (int) -> int;
}

builtin_double :: (x: int) -> int { return x * 2; }
builtin_negate :: (x: int) -> int { return -x; }

main :: () {
    for FUNCTIONS print("%(21) = %\n", it.name, it.call(21));
    print("the generated text:\n%", function_table());
}
```

A name with no `builtin_` procedure is now an error at compile time, pointing into the generated text. Error messages that point into generated text are harder to read than ones that point into a file, so use string generation only when a polymorphic procedure or a `#if` can't do the job. The list still has to be kept in step with the procedures; [Metaprograms](metaprograms.md) removes it.

## Code values and metaprograms

`#insert` also takes a `Code` value: a piece of syntax that has been parsed but not compiled into the program yet. Procedures that take and insert code are macros, the subject of [Macros and custom iteration](macros.md). Generating code from the description of a type is in [Type info and generated code](type-info.md), and [Compile-time execution](../metaprogramming/compile-time-execution.md) covers what a `#run` may and may not do. `#run` can also take over the build itself: choose what to compile, set the compiler's options and read every declaration as it is checked. A program that does this is a metaprogram ([Metaprograms](metaprograms.md)).

## calc so far

Three `#assert`s run calc on expressions with known answers each time it compiles. `FUNCTIONS` is written by `function_table` from `FUNCTION_NAMES`, and `SHOW_TOKENS` decides whether `calculate` prints its tokens. Set `SHOW_TOKENS :: true;` and Run, or break a case of `apply` and watch the build stop:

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

    result := calculate("2 * max(1, 4, 3)", variables,, allocator = temp, calc_trace = true);
    print("= %\n", result);
}

calculate :: (source: string, variables: [] Variable) -> result: int, error: string {
    tokens := tokenize(source);
    defer array_free(tokens);

    #if SHOW_TOKENS {
        for tokens print("% `%`\n", it.kind, it.text);
    }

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

The parser has grown repetitive. After nearly every call it checks for a null node and returns null itself, and after every expected token it checks the kind, fails, or moves on. Printing a tree to see what the parser built would need another switch over the node kinds, like `evaluate`'s. The next chapter folds both into macros.
