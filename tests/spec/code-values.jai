// Checks the rules of docs/spec/macros/code-values.md.
#import "Basic";
#import "Compiler";

// code.1: `#code` makes a value of type Code.
snippet :: #code seen_count += 1;
#assert type_of(snippet) == Code;

seen_count := 0;
return_free_check := 0;

// code.2: insertion at top level (a declaration from a string).
#insert "TOP_LEVEL_VALUE :: 17;";

// code.3: `#insert -> string { ... }` runs at compile time, at top level as well.
#insert -> string {
    return tprint("GENERATED_% :: %;", "SQUARE", 9 * 9);
}

// code.6: an operand that produces nothing inserts nothing.
nothing :: () {}
#insert #run nothing();

// code.8: Code rebuilt with compiler_get_code resolves at the insertion site; names it
// does not find there come from where the nodes were written.
rebuilt :: (code: Code) -> Code {
    root := compiler_get_nodes(code);
    return compiler_get_code(root);
}

evaluated :: (body: Code) -> int #expand {
    return #insert body;
}

// A macro's result type can be read from the code it was given, wherever the result type
// names the parameter. The parameter is found by its type, so an alias of Code and `$T/Code`
// work too.
value_of :: (body: Code) -> body.type #expand {
    return #insert body;
}

Quoted :: Code;

value_of_quoted :: (body: Quoted) -> body.type #expand {
    return #insert body;
}

value_of_restricted :: (body: $T/Code) -> body.type #expand {
    return #insert body;
}

address_of_copy :: (body: Code) -> *body.type #expand {
    copy := New(body.type);
    copy.* = #insert body;
    return copy;
}

in_a_view :: (body: Code) -> [] body.type #expand {
    result: [..] body.type;
    array_add(*result, #insert body);
    return result;
}

Box :: struct(T: Type) {
    value: T;
}

boxed :: (body: Code) -> Box(body.type) #expand {
    box: Box(body.type);
    box.value = #insert body;
    return box;
}

base_value := 100;

// `#code,typed` is typechecked where it is written, and compile-time code reads that it was.
typed_flag :: (code: Code) -> bool #compile_time {
    root := cast(*Code_Directive_Code) compiler_get_nodes(code);
    return (root.code_flags & .TYPED) != 0;
}

with_rebuilt :: (code: Code) #expand {
    offset := 7;
    copy :: #run rebuilt(code);
    #insert copy;
}

// code.9: an inserted Code expression is checked where it was written.
double_it :: (expr: Code) -> int #expand {
    local_value := 1000;
    return (#insert expr) * 2;
}

// code.11: `#insert,scope()` checks in the macro's scope, so the macro's names are visible.
index_total := 0;

each_index :: (count: int, body: Code) #expand {
    for 0..count - 1 {
        index := it;
        #insert,scope() body;
    }
}

// code.13: the verified program of the doc, with output collected instead of printed.
events: [..] string;

make_decl :: (name: string) -> string {
    return tprint("% :: 42;\n", name);
} @TempAllocates

#insert #run make_decl("ANSWER");

twice_with_defer :: (c: Code) #expand {
    for 0..1 {
        defer array_add(*events, tprint("d%", it));
        #insert,scope() c;
    }
}

code_val :: #code array_add(*events, "hi");

// A Code parameter of a plain procedure receives the argument as code, not as a value.
count_nodes :: (c: Code) -> int {
    root := compiler_get_nodes(c);
    return ifx root.kind == .BINARY_OPERATOR then 1 else 0;
}

evaluate :: (c: Code) -> int #expand {
    return #insert c;
}

twice :: (c: Code) #expand {
    #insert c;
    #insert c;
}

caller_cleanup :: (caller := #scope_caller) #expand {
    defer,scope(caller) array_add(*events, "caller cleanup");
}

null_flag :: (code: Code) -> bool #compile_time {
    root := cast(*Code_Directive_Code) compiler_get_nodes(code);
    return (root.code_flags & .NULL) != 0;
}

// A `Code` variable holding the empty code is false at run time, as `#if` has it.
holds_code :: (code: Code) -> bool {
    if code return true;
    return false;
}

// Typechecking, "Type member": a `#code { ... }` block has the type `void`.
BLOCK :: #code {
    inner := 1;
};

#assert BLOCK.type == void;

// Insertion, "Scope and procedure calls": a call can be assembled from code nodes, here with one
// argument replaced.
add_three :: (a: int, b: int, c: int) -> int {
    return a + b + c;
}

assembled :: () -> Code {
    root := compiler_get_nodes(#code add_three(1, 2, 3));
    call := cast(*Code_Procedure_Call) root;
    (cast(*Code_Literal) call.arguments_unsorted[2].expression)._s64 = 30;

    return compiler_get_code(call);
}

// Insertion, "Source locations": generated nodes with no location are accepted.
generated :: () -> Code {
    sum := New(Code_Binary_Operator);
    sum.operator_type = cast(type_of(sum.operator_type)) #char "+";
    sum.left = make_integer_literal(41);
    sum.right = make_integer_literal(1);

    return compiler_get_code(sum);
}

// Typechecking, "Type member": for a `Code` value that is not constant, `get_root_type` gives the
// type.
check_root_type :: () {
    code := #code "text";
    status, type := get_root_type(code);

    assert(status == .SUCCESS && type == string, "the type of a Code variable: % %", status, type);
}

#run check_root_type();

check_built_from_nodes :: () {
    call :: #run assembled();
    sum :: #run generated();

    assert((#insert call) == 33, "a call assembled from nodes");
    assert((#insert sum) == 42, "nodes with no location");
}

main :: () {
    check_built_from_nodes();
    assert(!holds_code(#code,null) && holds_code(#code null));
    empty: Code;

    assert(!empty);
    empty = #code,null;
    assert(!empty && !holds_code(empty));
    #assert !#run holds_code(#code,null);
    #assert #run holds_code(#code 1);

    // `#code null` holds the expression `null`, and is not the empty code `#code,null`.
    #assert (#code null).type == *void;
    assert(value_of(null) == null);
    #assert type_of(null) == *void;
    #assert null_flag(#code #code,null);
    #assert !null_flag(#code #code null);

    assert(value_of(#code 41 + 1) == 42);
    assert(value_of(#code "s") == "s");
    assert(value_of_quoted(#code "quoted") == "quoted");
    assert(value_of_restricted(#code 2.5) == 2.5);
    assert(address_of_copy(#code 7).* == 7);
    assert(in_a_view(#code true)[0]);
    assert(boxed(#code 9).value == 9);

    // Two calls with different code of one type each insert their own code.
    first := value_of(#code 1 + 1);
    second := value_of(#code 2 + 2);

    assert(first == 2 && second == 4);

    #assert typed_flag(#code #code,typed 1 + 2);
    #assert !typed_flag(#code #code 1 + 2);

    local := 40;

    assert(evaluated(#code,typed local + 2) == 42, "typed code reads a local of its own scope");

    // Code values: `#code` gives a value of type Code, and its text only has to parse.
    parsed :: #code this_name_does_not_exist + 1;

    #assert type_of(parsed) == Code;

    // Code directive: a braced block is a scope of its own, so its locals do not leak.
    scoped :: #code {
        inner := 1;
        inner += 1;
    };

    inner := 10;

    #insert scoped;
    assert(inner == 10);

    // Typechecking: the typed form carries a type; the untyped form is only checked where it is inserted.
    typed :: #code,typed 3 + 4;

    assert(#run typed.type == int);

    // COMPILER: reading `.type` of a `#code,null` value should be an error; see negative/code-values-null-type.

    // Passing code: a Code argument is the expression itself.
    counted :: #run count_nodes(#code 1 + 2);

    assert(counted == 1);
    macro_total := 0;

    twice(#code macro_total += 5);
    assert(macro_total == 10);

    // The `no_block` option is accepted on `#code` and the code is inserted like any other.
    after_block := 1;

    twice(#code,no_block after_block += 1);
    assert(after_block == 3);

    // `code_of` returns the code of its argument, with the constants substituted.
    LIMIT :: 3;
    limit_code :: code_of(LIMIT + 1);

    #assert type_of(limit_code) == Code;
    assert(evaluate(limit_code) == 4);

    // Insertion adds no call: the inserted statements run in the surrounding procedure.
    twice(#code return_free_check += 1);

    // code.2 / code.4: statement position; the Code value contributes its statements.
    #insert snippet;
    #insert snippet;
    assert(seen_count == 2, "code.4: inserting a statement Code twice runs it twice");

    block :: #code {
        seen_count += 10;
        seen_count *= 2;
    };

    #insert block;
    assert(seen_count == 24, "code.4: a block Code yields all its statements");

    // code.2: expression position.
    value := #insert #code 3 + 4;

    assert(value == 7, "code.2: #insert in expression position");
    assert(TOP_LEVEL_VALUE == 17, "code.2: top-level #insert of a string");

    // code.3: `-> Code` and `-> string` bodies at statement level.
    counter := 1;

    #insert -> Code {
        return #code counter += 41;
    };

    assert(counter == 42, "code.3: #insert -> Code");

    #insert -> string {
        return "counter *= 2;";
    };

    assert(counter == 84, "code.3: #insert -> string");
    assert(GENERATED_SQUARE == 81, "code.3: top-level #insert -> string");

    // code.8
    with_rebuilt(#code base_value += offset);
    assert(base_value == 107, "code.8: rebuilt code sees the insertion site and its origin");

    // code.9
    local_value := 5;

    assert(double_it(#code local_value + 1) == 12, "code.9: Code expression uses its defining scope");

    // code.10: a string in expression position is checked in the insertion scope.
    here := 20;
    sum := #insert "here + 1";

    assert(sum == 21, "code.10: string expression sees insertion-scope names");
    product := (#insert "here + 1") * 2;

    assert(product == 42, "code.10: string is parsed as a parenthesized expression");

    // code.11
    index_total = 0;
    each_index(4, #code {
        index_total += index;
    });
    assert(index_total == 6, "code.11: #insert,scope() sees the macro's locals");

    // code.13
    assert(ANSWER == 42, "code.13: ANSWER");
    twice_with_defer(#code array_add(*events, "body"));
    #insert code_val;

    #insert -> string {
        return "array_add(*events, \"from string\");";
    };

    x := 5;

    #insert #run tprint("x += %;", 3);
    assert(x == 8, "code.13: x is 8");
    expected :: string.["body", "d0", "body", "d1", "hi", "from string"];

    assert(events.count == expected.count, "code.13: events length");
    for expected assert(events[it_index] == it, "code.13: events order");

    {
        caller_cleanup();
        assert(events.count == expected.count, "caller-scoped defer stays pending until caller scope exits");
    }

    assert(events.count == expected.count + 1 && events[expected.count] == "caller cleanup");
}
