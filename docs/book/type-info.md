# Type info and generated code

`print_tree` knows each node type by hand: for a `Binary_Node` it prints the operator, for a `Call_Node` the function's name, and nothing else. A member added to a node is invisible until someone remembers to print it, and a new node type needs a new case. Every Jai type can describe itself: `type_info(T)` returns a record with the type's kind, size and, for a struct, its members with their names, types, offsets and notes. The same records are available while compiling, so a `#run` can read the node types and write the printer.

This is also how `print` shows a struct it has never seen, and how a serializer or a structure-of-arrays layout can be written once for every struct.

## Types are values

A type is a value of type `Type`. It can be stored, compared, printed and passed to a procedure, and `type_of(x)` gives the type of an expression. The program keeps a list of its node types:

```jai
#import "Basic";

Number_Node :: struct {
    value: int;
}

Binary_Node :: struct {
    left, right: *Number_Node;
}

NODE_TYPES :: Type.[Number_Node, Binary_Node];

main :: () {
    print("%\n", NODE_TYPES);
    for NODE_TYPES print("% takes % bytes\n", it, (cast(*Type_Info) it).runtime_size);

    node: Binary_Node;
    print("node is a Binary_Node: %\n", type_of(node) == Binary_Node);
}
```

`size_of` needs a type known while compiling; a `Type` in a variable is a pointer to its `Type_Info` record, which has the size too.

## Reading a struct's members

`type_info(T)` returns a pointer to a `Type_Info` record. For a struct it is a `Type_Info_Struct`, whose `members` list each field, constants included (their `flags` have `CONSTANT`). Text after `@` on a member is a note, stored in `notes` for code like this to read. One polymorphic procedure prints every member of any node, and follows the members that point at other nodes:

```jai
#import "Basic";

Number_Node :: struct {
    value: int;
    source: string; @NoDump
}

Pair_Node :: struct {
    label: string;
    left, right: *Number_Node;
}

dump_fields :: (node: *$T, depth := 0) {
    print("%\n", T);

    for member: type_info(T).members {
        if array_find(member.notes, "NoDump") continue;

        field := (cast(*u8) node) + member.offset_in_bytes;
        for 0..depth print("  ");
        print("%: ", member.name);

        if cast(Type) member.type == *Number_Node {
            dump_fields((cast(**Number_Node) field).*, depth + 1);
        } else {
            print("%\n", Any.{ member.type, field });
        }
    }
}

main :: () {
    a := Number_Node.{ value = 1, source = "1" };
    b := Number_Node.{ value = 2, source = "2" };
    pair := Pair_Node.{ label = "sum", left = *a, right = *b };
    dump_fields(*pair);
}
```

`field` is the member's address: the node's address plus the member's offset. Each plain member is wrapped in an `Any`, which is a type record and a pointer to a value; `print` reads the record to decide how to show the value. Notes are never interpreted by the compiler, so `@NoDump` means whatever the code that reads it decides.

## `Any`

A parameter of type `..Any` takes values of every type, each with its type record attached. That is how `print` is declared:

```jai
#import "Basic";

kinds :: (values: ..Any) {
    for values print("% is %, % bytes\n", it, it.type.type, it.type.runtime_size);
}

main :: () {
    kinds(42, "width", 2.5, true);
}
```

`it.type.type` is the kind of type (`INTEGER`, `STRING`, `STRUCT` and so on), the field a procedure switches on to handle each kind. An `Any` does not copy or own its value: it points at it, so it is valid only as long as the value is.

## Writing code from types

`dump_fields` needs the node's real type, but the tree holds `*Node`, whose kind is only known at run time. Something has to switch on the kind and cast to the right type, one case per node type. A `#run` can write that switch from `NODE_TYPES`, and `#insert` compiles it:

```jai
#import "Basic";

Node_Kind :: enum { NUMBER; NEGATE; }

Node :: struct {
    kind: Node_Kind;
}

Number_Node :: struct {
    KIND :: Node_Kind.NUMBER;
    using #as base: Node;
    value: int;
}

Negate_Node :: struct {
    KIND :: Node_Kind.NEGATE;
    using #as base: Node;
    operand: *Node;
}

NODE_TYPES :: Type.[Number_Node, Negate_Node];

// Writes `dump`, with one case per type in NODE_TYPES.
dump_procedure :: () -> string {
    builder: String_Builder;
    append(*builder, "dump :: (node: *Node, depth := 0) {\n    if #complete node.kind == {\n");
    for NODE_TYPES print_to_builder(*builder, "        case %1.KIND; dump_fields(cast(*%1) node, depth);\n", it);
    append(*builder, "    }\n}\n");
    return builder_to_string(*builder);
}

#insert #run dump_procedure();

dump_fields :: (node: *$T, depth: int) {
    print("%\n", T);

    for member: type_info(T).members {
        type := cast(Type) member.type;
        if member.flags & .CONSTANT || type == Node continue;

        field := (cast(*u8) node) + member.offset_in_bytes;
        for 0..depth print("  ");
        print("%: ", member.name);

        if type == *Node dump((cast(**Node) field).*, depth + 1);
        else print("%\n", Any.{ member.type, field });
    }
}

main :: () {
    seven := Number_Node.{ kind = .NUMBER, value = 7 };
    negated := Negate_Node.{ kind = .NEGATE, operand = *seven };
    dump(*negated);

    print("\nthe generated text:\n%", dump_procedure());
}
```

`dump_fields` skips `KIND` because it is a constant, and `base` because every node has one. `dump` and `dump_fields` call each other, one generated and one written by hand. The generated switch is `#complete`, so a node kind added to `Node_Kind` but not to `NODE_TYPES` stops the build at the switch.

Generated text should be a last resort: error messages point into it, and an editor cannot follow it. A polymorphic procedure, `#if` or a macro are easier to read when they can do the job; here the switch is the one part they can't write. The standard library's [Soa](../../stdlib/Soa) module generates a structure of arrays from a struct's members the same way.

## Keeping type info small

Type info that a program reads is stored in the executable. Only the records the program needs are kept, and a struct can opt out of more ([Reflection and type info](../metaprogramming/reflection-and-type-info.md)). While compiling, a metaprogram sees every declaration as it is type-checked, and can generate code for all structs with a given note instead of one at a time ([Metaprograms](metaprograms.md)).

## calc so far

`print_tree` is gone. `dump` is generated from `NODE_TYPES`, and `dump_fields` prints every member of a node. `Call_Node.function` is marked `@NoDump`, since a procedure's address says nothing useful. A member added to a node now shows up in the dump with no other change:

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
    function: Builtin; @NoDump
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
    dump(tree);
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

// The node types dump knows. A new node type goes here.
NODE_TYPES :: Type.[Number_Node, Binary_Node, Call_Node];

// Writes `dump`, with one case per type in NODE_TYPES.
dump_procedure :: () -> string {
    builder: String_Builder;
    append(*builder, "dump :: (node: *Node, depth := 0) {\n    if #complete node.kind == {\n");
    for NODE_TYPES print_to_builder(*builder, "        case %1.KIND; dump_fields(cast(*%1) node, depth);\n", it);
    append(*builder, "    }\n}\n");
    return builder_to_string(*builder);
}

#insert #run dump_procedure();

// Prints every member of a node, and the nodes it points to below it.
dump_fields :: (node: *$T, depth: int) {
    print("%\n", T);

    for member: type_info(T).members {
        if member.flags & .CONSTANT continue; // KIND
        type := cast(Type) member.type;
        if type == Node || array_find(member.notes, "NoDump") continue;

        field := (cast(*u8) node) + member.offset_in_bytes;
        for 0..depth print("  ");
        print("%: ", member.name);

        if type == *Node {
            dump((cast(**Node) field).*, depth + 1);
        } else if type == [] *Node {
            print("\n");
            for (cast(*[] *Node) field).* {
                for 0..depth print("  ");
                print("- ");
                dump(it, depth + 2);
            }
        } else {
            print("%\n", Any.{ member.type, field });
        }
    }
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

The calculator is complete as a program; what remains is how it is built. `FUNCTION_NAMES` from [Running code while compiling](compile-time.md) is still a list kept by hand, and nothing checks that a builtin follows the calculator's conventions. The next chapter builds it with a metaprogram that finds the builtins itself.

The [reflection reference](../metaprogramming/reflection-and-type-info.md) lists every `Type_Info` variant and its fields.
