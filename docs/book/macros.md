# Macros and custom iteration

The parser checks for failure after nearly every step. Each call to a parse procedure is followed by `if !node return null;`, and each expected token by a test of its kind, a `return fail(...)` and a `next`. A procedure can't factor that out, because a procedure cannot make its caller return. Printing a tree has the same shape of problem: every walk over the nodes repeats a switch on the kind to find the children.

A Jai macro is a procedure marked `#expand`. Each call inserts its body at the call site and checks it there, where it can read and declare the caller's variables, return from the caller and schedule the caller's `defer`s. Macros are also how `for` works over your own data structures, such as a node's children.

## Backtick names

Inside a macro, a name written with a backtick in front refers to the caller's scope. `` `return `` returns from the procedure that called the macro. `try` passes a node through, or returns null from its caller, and `expect` reads a token or fails its caller. Here they are on a parser for a digit in parentheses:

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

`` `defer `` runs at the end of the caller's block rather than the macro's, so a macro can set something up and schedule its cleanup in one line. A trace can show where the parser is, with one line at the top of each procedure:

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

`#code` turns a piece of syntax into a value of type `Code` without running it. A macro that takes a `Code` parameter inserts it with `#insert`, wherever and as often as it likes. The inserted code is compiled in the caller's scope, so it sees the caller's variables. The main loop runs each expression with temporary storage and resets it after; a macro can own that pattern:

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

## `for` over your own types

`for x: value` looks for a macro named `for_expansion` whose first parameter takes the type of `value`. It receives the value (or a pointer to it), the loop body as `Code`, and flags such as whether the loop was written `for *` or `for <`. The macro declares `it` and `it_index` in the caller with backticks and inserts the body for each element. The expansion takes a `*Node` and walks its operands, whatever the kind:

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

`break` and `continue` in the body act on the macro's own loop. `for child, index: node` renames the loop variables as it does for arrays, and a second macro with another name, used as `for :name node`, walks the same type a different way.

The loop compiles to the `for` the macro wrote, with the body pasted in: there is no iterator object, no closure and no call per element. The standard library's [Soa](../../stdlib/Soa) module uses a `for_expansion` to loop over a structure of arrays as if it were an array of structs.

## The calculator so far

The parser uses `try` and `expect`, which removes every hand-written null check from it. `calculate` is split into `parse` and `evaluate`, so a tree can be printed, and `print_tree` walks a tree with `for child: node`:

```jai program=calculator/macros.jai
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
```

`print_tree` still has a hand-written case for each kind, which shows the one member it picked and nothing else. A new node type needs a new case, and a new member is never shown until someone adds it. The next chapter has the compiler write the printer from the node types themselves.

The [macros reference](../language/macros-and-custom-iteration.md) lists the remaining rules, such as which names a backtick can reach and how expansions forward to each other.
