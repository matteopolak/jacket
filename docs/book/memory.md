# The context and allocators

calc allocates and never frees. Each expression makes a token array, a node for every number and operator, and for a bad expression an error message, and only the token array is ever given back. Jai has no garbage collector and no ownership checker: memory a program asks for stays until the program returns it. This chapter shows two ways to return it, by hand and with an allocator chosen by the caller, and the mechanism behind the second: the context, a value every procedure receives without declaring it.

## Pointers

`*T` is the type of a pointer to a `T`. `*x` takes the address of `x`, and `p.*` is the value `p` points at. calc's tree is made of pointers: each operator node points at its two operands.

```jai
#import "Basic";

main :: () {
    total := 10;
    p := *total;

    p.* += 5;
    print("total is now %\n", total);

    missing: *int;
    print("an empty pointer is null: %\n", missing == null);
}
```

A pointer starts as `null`, like every other variable starts at zero. Reading through a null pointer stops a debug build with a message, instead of reading address zero. calc's parser returns a null `*Node` to say it failed.

## New and free

Local variables live until their block ends. Data that has to outlive the procedure that made it is allocated: `New(T)` makes a `T` with its starting values and returns a pointer, and `free` gives the memory back. calc's nodes outlive `parse_expression`, so they come from `New`. Freeing a tree by hand means walking it:

```jai
#import "Basic";

Node :: struct {
    value: int;
    left, right: *Node; // both null for a number
}

leaf :: (value: int) -> *Node {
    node := New(Node);
    node.value = value;
    return node;
}

pair :: (left: *Node, right: *Node) -> *Node {
    node := New(Node);
    node.left = left;
    node.right = right;
    return node;
}

free_tree :: (node: *Node) -> freed: int {
    if !node return 0;
    freed := 1 + free_tree(node.left) + free_tree(node.right);
    free(node);
    return freed;
}

main :: () {
    tree := pair(leaf(1), pair(leaf(2), leaf(3)));
    print("freed % nodes\n", free_tree(tree));
}
```

It works, and it is one more procedure to keep in step with the node types, plus a `free` for the error message, plus care on every error path that returns half a tree. Forgetting any of it is a leak: harmless in a program this short, a slow growth in one that runs for days. [Testing](testing.md) shows how `jacket test` fails a test that leaks, and [Memory safety and the linter](memory-safety.md) shows what `jacket lint` finds without running anything. `NewArray(n, T)` allocates an array of `n` values, and `array_free` releases it.

## The context

Every procedure receives a hidden value called `context`. It carries what most code needs but should not have to pass around by hand: the allocator, the logger, the temporary storage, and the current thread's index. `New`, `array_add`, `sprint` and the rest allocate with `context.allocator`, so the caller of calc can decide where calc's memory comes from without calc taking a parameter for it.

`push_context` and `push_allocator` change the context for a block and everything that block calls, then put it back:

```jai
#import "Basic";

main :: () {
    log("this goes to the default logger");

    quiet := context;
    quiet.logger = (message: string, data: *void, info: Log_Info) {
        print("[calc] %\n", message);
    };

    push_context quiet {
        log("this goes to the replacement");
        helper();
    }

    log("and back to the default");
}

helper :: () {
    log("helper logs too, without knowing why");
}
```

`helper` takes no parameters and was written with no idea of what logger it would get. The caller chooses the logger, or the allocator, for code it does not control. The [implicit context reference](../language/context.md) lists every field and the exact rules.

For a single call, `,,` after the arguments sets context fields for that call only. `calculate(source, variables,, temp)` runs calc with temporary storage as its allocator, because `temp` is an allocator and the bare form sets `context.allocator`; `allocator = temp` spells the field out, and several fields can be set at once.

## Adding to the context

The trace from [Switches, loops and defer](control-flow.md) was a `trace` parameter. It went away with the parser, because every parse and evaluate procedure would have to take it and pass it on. `#add_context` at file level adds a field to the context of the whole program instead, with a starting value. Every procedure can read and change it, and a change is seen by everything called afterwards:

```jai
#import "Basic";

#add_context calc_trace: bool;

evaluate :: (depth: int) -> int {
    if depth == 0 return 1;
    result := 2 * evaluate(depth - 1);
    if context.calc_trace print("  depth % -> %\n", depth, result);
    return result;
}

main :: () {
    print("%\n", evaluate(3));
    print("%\n", evaluate(3,, calc_trace = true));
}
```

Only the second call traces, and no procedure between `main` and the `print` mentions the flag. A library can add a field this way for its own state, such as a profiler's current zone, without changing the signatures of the procedures between where it is set and where it is read.

## Allocators

An allocator is a procedure and a pointer to its data. Swapping `context.allocator` changes where all allocations in a block go. This one counts requests before passing each one on to the default allocator:

```jai
#import "Basic";

Counts :: struct {
    allocations: int;
    frees: int;
}

counting :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    counts := cast(*Counts) data;
    if mode == .ALLOCATE || mode == .RESIZE counts.allocations += 1;
    if mode == .FREE counts.frees += 1;
    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

main :: () {
    counts: Counts;

    {
        push_allocator(.{ counting, *counts });

        numbers: [..] int;
        for 1..1000 array_add(*numbers, it);
        array_free(numbers);
    }

    print("% allocations, % frees\n", counts.allocations, counts.frees);
}
```

The array grows by doubling, so a thousand adds ask for memory only eight times. The standard library has allocators for common patterns, such as a pool that frees everything at once ([Pool](../../stdlib/Pool)) and an arena ([Extensions/Frame_Arena](../extensions/frame-arena.md)).

## Temporary storage

Everything calc allocates lives exactly as long as one expression. Temporary storage fits that: a big block handed out from the front and reset all at once, so there is nothing to free one by one. `tprint` formats into it, `talloc` allocates from it, and `temp` is the allocator that hands it out.

```jai
#import "Basic";

label :: (n: int) -> string {
    return tprint("input #%", n);
}

main :: () {
    for line: 1..3 {
        for 1..2 print("line %: %\n", line, label(it));

        // Everything tprint made for this line goes at once.
        reset_temporary_storage();
    }
}
```

The program decides when temporary storage is reset: once per frame in a game, once per request in a server, once per expression in calc. A string from `tprint` that is kept past the reset points at memory that will be reused, which is the bug `jacket lint` reports as `temp_storage_escape` ([Memory safety and the linter](memory-safety.md)). To keep such a string, copy it with `copy_string`, which uses `context.allocator`.

## calc so far

`main` first runs calc with the counting allocator, which shows the leak. Then it calls `calculate(...,, temp)` and resets temporary storage after each expression, which frees everything calc made for it at once. The parser did not change: it still calls `New` and builds strings, and the caller decided where that memory goes. The last call sets two context fields, the allocator and `calc_trace`:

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

Variable :: struct {
    name: string;
    value: int;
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

Parser :: struct {
    tokens: [] Token;
    index: int;
    variables: [] Variable;
    error: string;
    error_at: Token;
}

main :: () {
    variables := Variable.[.{ "width", 12 }, .{ "height", 5 }];
    inputs := string.["width * height", "2 * (width + height)", "2 * (3 +", "width * depth"];

    // The default allocator: count what calc asks for and what it gives back.
    counts: Counts;
    {
        push_allocator(.{ counting, *counts });
        for inputs calculate(it, variables);
    }
    print("% allocations, % frees\n", counts.allocations, counts.frees);

    // Temporary storage, reset after each input.
    for inputs {
        result, error := calculate(it, variables,, temp);
        if error print("%:\n%\n", it, error);
        else print("% = %\n", it, result);
        reset_temporary_storage();
    }

    result := calculate("1 + 2 * 3", variables,, allocator = temp, calc_trace = true);
    print("= %\n", result);
}

Counts :: struct {
    allocations: int;
    frees: int;
}

// Counts requests, then passes them on to the default allocator.
counting :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    counts := cast(*Counts) data;
    if mode == .ALLOCATE || mode == .RESIZE counts.allocations += 1;
    if mode == .FREE counts.frees += 1;
    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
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

        node := New(Binary_Node);
        node.kind = .BINARY;
        node.op = token.op;
        node.left = left;
        node.right = right;
        left = node;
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
            for p.variables {
                if it.name == token.text {
                    next(p);
                    return number(it.value);
                }
            }
            return fail(p, "unknown name");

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

number :: (value: int) -> *Node {
    node := New(Number_Node);
    node.kind = .NUMBER;
    node.value = value;
    return node;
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

calc now has variables and no leaks. Next it gets functions, `max(width, height)`, which need a second table looked up by name, and a third kind of node, which needs a third copy of the code that allocates a node and sets its kind. The next chapter writes each of those once, for every type.

Reference: [context](../language/context.md), the [default allocator](../stdlib/default-allocator.md) and the [memory debugger](../stdlib/memory-debugger.md).
