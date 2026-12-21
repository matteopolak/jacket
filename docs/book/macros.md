# Macros and custom iteration

The parser checks for failure after nearly every step. Each call to a parse procedure is followed by `if !node return null;`, and each expected token by a test of its kind, a `return fail(...)` and a `next`. A procedure can't factor that out, because a procedure cannot make its caller return. Printing a tree has the same shape of problem: every walk over the nodes repeats a switch on the kind to find the children.

A Jai macro is a procedure marked `#expand`. Each call inserts its body at the call site and checks it there, where it can read and declare the caller's variables, return from the caller and schedule the caller's `defer`s. Macros are also how `for` works over your own data structures, such as a node's children.

## Returning from the caller

Inside a macro, a plain `return` leaves the macro. `return,invoker` returns from the procedure that invoked the macro instead. `try` passes a node through, or returns null from its caller, and `expect` reads a token or fails its caller:

```jai program=calculator/macros.jai
// The node, or a return of null from the procedure that called try.
try :: (node: *Node) -> *Node #expand {
    if !node return,invoker null;
    return node;
}

// Reads a token of the given kind, or fails the procedure that called expect.
expect :: (p: *Parser, kind: Token_Kind, message: string) #expand {
    if peek(p).kind != kind return,invoker fail(p, message);
    next(p);
}
```

`parse_call` reads a function's arguments with both, and has no null check or token test of its own:

```jai program=calculator/macros.jai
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
```

A plain procedure could record the error, but it could not make `parse_call` return. The macro's own names, such as `node` in `try` and `kind` in `expect`, belong to the macro and cannot clash with the caller's.

A parameter whose default is `#scope_caller` receives the scope the macro is called from, as a value of type `Scope`. `defer,scope(caller)` runs a statement at the end of that scope rather than the macro's, so a macro can set something up and schedule its cleanup in one line. A trace can show where the parser is, with one line at the top of each procedure:

```jai
#import "Basic";

#add_context calc_trace: bool;

// Traces entering and leaving the procedure that calls it.
traced :: (label: string, caller := #scope_caller) #expand {
    if context.calc_trace print("> %\n", label);
    defer,scope(caller) if context.calc_trace print("< %\n", label);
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

Older code writes these with a backtick: `` `return `` for `return,invoker`, `` `defer `` for a `defer` into the caller's scope, and `` `name := value; `` for a variable declared in the caller's scope. They still work. `#insert `Name;` inserts the code that `Name` holds in the caller.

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

## Scopes as values

A `Scope` can be handed along. When a macro calls another macro, the inner one's `#scope_caller` is the outer macro's body, so the outer one passes its own caller's scope on. `scope.name` finds `name` the way an identifier written there would, looking outward through the enclosing scopes as far as the file and the module:

```jai
#import "Basic";

// Reads `depth` from the scope it is given and from the scope it is called in.
report :: (outer: Scope, inner := #scope_caller) #expand {
    print("outer depth %, inner depth %\n", outer.depth, inner.depth);
}

// Declares its own `depth` and passes its caller's scope on.
nested :: (caller := #scope_caller) #expand {
    depth := 2;
    report(caller);
}

main :: () {
    depth := 1;
    nested(); // outer depth 1, inner depth 2
}
```

`caller.depth = 5` assigns the caller's variable, and `caller.some_procedure()` calls a procedure visible there. A `Scope` exists only while compiling, so it can be passed to other macros or kept in a constant but not stored in a variable or passed to an ordinary procedure.

## `for` over your own types

`for x: value` looks for a macro named `for_expansion` whose first parameter takes the type of `value`. It receives the value (or a pointer to it), the loop body as `Code`, flags such as whether the loop was written `for *` or `for <`, and two scopes. For each element, the macro binds its `it` and `it_index` into the `iterators` scope with `#scope_bind` and inserts the body into `body_scope`, where those names are visible. The expansion takes a `*Node` and walks its operands, whatever the kind:

```jai program=calculator/macros.jai
// Lets `for child: node` walk the operands of any node.
for_expansion :: (node: *Node, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope) #expand {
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
        it := child;
        it_index := index;
        #scope_bind(iterators)(it, it_index);
        #insert,scope(body_scope) body;
    }
}
```

`calculate` is now split into `parse` and `evaluate`, so `main` can print a tree. `print_tree` prints a node and walks its operands with `for child: node`:

```jai program=calculator/macros.jai
print_tree :: (node: *Node, depth := 0) {
    for 1..depth print("  ");

    if #complete node.kind == {
        case .NUMBER; print("%\n", (cast(*Number_Node) node).value);
        case .BINARY; print("%\n", (cast(*Binary_Node) node).op);
        case .CALL; print("%()\n", (cast(*Call_Node) node).name);
    }

    for child: node print_tree(child, depth + 1);
}
```

`break` and `continue` in the body act on the macro's own loop. `for child, index: node` renames the loop variables as it does for arrays, and a second macro with another name, used as `for :name node`, walks the same type a different way.

The loop compiles to the `for` the macro wrote, with the body pasted in: there is no iterator object, no closure and no call per element. The standard library's [Soa](../../stdlib/Soa) module uses a `for_expansion` to loop over a structure of arrays as if it were an array of structs.

`print_tree` still has a hand-written case for each kind, which shows the one member it picked and nothing else. A new node type needs a new case, and a new member is never shown until someone adds it. The next chapter has the compiler write the printer from the node types themselves.

The [macros reference](../spec/macros/macros.md) lists the remaining rules, such as the other directives that name scopes and how expansions forward to each other.
