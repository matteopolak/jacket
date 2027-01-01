// Conformance for docs/spec/macros/scope-values.md.
#import "Basic";
#import "Compiler";

LIMIT :: 100;

twice :: (x: int) -> int {
    return x * 2;
}

// Scope values: a member of a Scope resolves in that scope, then outward; it can be
// assigned and called.
bump :: (caller := #scope_caller) #expand {
    total := 1000;
    caller.total += 1;
    assert(caller.LIMIT == 100 && caller.twice(caller.total) == 2 * caller.total, "enclosing scopes are searched outward");
}

peek :: (where: Scope) -> int #expand {
    return where.inner;
}

// Caller scope: a default of #scope_caller binds to the calling code, and a Scope value can
// be passed on; the receiver looks up names in both scopes.
Sum :: (c1: Scope, c2 := #scope_caller) -> int #expand {
    return c1.value + c2.value;
}

Add_Values :: (c1 := #scope_caller) -> int #expand {
    value := 19;
    return Sum(c1);
}

remember :: (here := #scope_caller) -> int #expand {
    return peek(here);
}

// Ordinary parameters may come first; a return type may be declared.
find :: (path: string, caller := #scope_caller) -> bool #expand {
    return caller.found == path;
}

// Scope directives.
each_row :: (rows: int, body: Code) #expand {
    names :: #scope_make(#scope_parent(body));
    inner :: #scope_make(names);

    for row: 0..rows - 1 {
        square := row * row;
        #scope_bind(names)(row, square);
        #insert,scope(inner) body;
    }
}

deeper :: (s: Scope) -> string #expand {
    below :: #scope_make(s);
    return below.label;
}

twice_region :: (body: Code) #expand {
    region :: #scope_make(#scope_parent(body));

    for 1..2 {
        #insert,scope(region) body;
    }
}

// Inserting code with `#insert,scope`: a `for_expansion` binds the loop names and inserts the body.
Ring :: struct {
    values: [4] int;
    start: int;
}

for_expansion :: (ring: *Ring, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope) #expand {
    for step: 0..ring.values.count - 1 {
        it := ring.values[(ring.start + step) % ring.values.count];
        it_index := step;
        #scope_bind(iterators)(it, it_index);
        #insert,scope(body_scope)(remove = #assert false "a ring cannot remove") body;
    }
}

// A `Code` parameter can be the target scope: the code goes where the argument came from.
assign_nine :: (filter_code: Code) #expand {
    #insert,scope(filter_code) #code {
        target = 9;
    };
}

// A different scope for each instantiation of a polymorphic procedure.
read_x :: (caller := #scope_caller) -> int #expand {
    return caller.x;
}

poly_by_type :: (v: $T) -> int {
    x := 5;
    #if T == int x = 7;
    return read_x();
}

poly_by_value :: ($T: Type, v: T) -> int {
    x := cast(int) v + 100;
    return read_x();
}

poly_modify :: (v: $T) -> int #modify {
    return T == int || T == string;
} {
    x := 9;
    return read_x();
}

// A `#scope_caller` default through several macro levels: each level passes its own caller on or
// lets the next level default to the level above.
level_0 :: (s := #scope_caller) -> int #expand {
    return s.depth;
}

level_1 :: (s := #scope_caller) -> int #expand {
    return level_0(s);
}

level_2 :: (s := #scope_caller) -> int #expand {
    depth := 1000;
    return level_1(s) + level_0();
}

level_3 :: () -> int #expand {
    depth := 77;
    return level_2();
}

// `#scope_caller` inside a `for_expansion` and inside the loop body it inserts.
Bag :: struct {
    count: int;
}

for_expansion :: (bag: *Bag, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope) #expand {
    depth := 1000;

    for step: 0..bag.count - 1 {
        it := step;
        it_index := step;
        #scope_bind(iterators)(it, it_index);
        #insert,scope(body_scope) body;
    }
}

sum_depth :: (s := #scope_caller) -> int #expand {
    return s.depth + s.it;
}

// Code is inserted where the scope says, not where the macro that inserts it is declared.
insert_into :: (target: Scope, body: Code) #expand {
    x := 100;
    #insert,scope(target) body;
}

insert_via :: (target: Scope, body: Code) #expand {
    x := 300;
    insert_into(target, body);
}

insert_nested :: (a: Scope, b: Scope, body: Code) #expand {
    x := 200;
    insert_via(a, body);
    insert_via(b, body);
}

// A name bound into a scope replaces the earlier ones for the lookups that follow it.
rebind :: (s := #scope_caller) #expand {
    q := 1;
    #scope_bind(s)(q);
}

// "Scope directives in code nodes": the nodes a metaprogram reads for each scope directive.
scope_nodes :: () -> string {
    root, nodes := compiler_get_nodes(#code {
        x := 1;
        here :: #scope_current;
        caller :: #scope_caller;
        declared :: #scope_ident(x);
        written :: #scope_parent(body);
        made :: #scope_make(here);

        #scope_bind(made)(x, here);
        #scope_file;
        #scope_export;
        #scope_module;
    });
    builder: String_Builder;

    for nodes {
        if it.kind == .DIRECTIVE_GET_SCOPE {
            get := cast(*Code_Directive_Get_Scope) it;

            print_to_builder(*builder, "%", get.get_scope_type);
            if get.argument print_to_builder(*builder, "(%)", get.argument.kind);
            append(*builder, " ");
        }

        if it.kind == .DIRECTIVE_BIND_SCOPE {
            bind := cast(*Code_Directive_Bind_Scope) it;

            print_to_builder(*builder, "bind(%)", bind.scope_argument.kind);
            for ident: bind.idents print_to_builder(*builder, " %", ident.name);
            append(*builder, " ");
        }

        if it.kind == .DIRECTIVE_SET_SCOPE append(*builder, "set ");
    }

    return builder_to_string(*builder);
}

// Code built from these nodes compiles back to the same directive.
current_scope :: () -> Code {
    root := compiler_get_nodes(#code #scope_current);

    return compiler_get_code(root);
}

check_scope_nodes :: () {
    wanted :: "CURRENT CALLER IDENT(IDENT) PARENT(IDENT) MAKE(IDENT) bind(IDENT) x here set set set ";
    got :: #run scope_nodes();

    assert(got == wanted, "scope directive nodes: %", got);

    local := 7;
    rebuilt :: #run current_scope();
    scope :: #insert rebuilt;

    assert(scope.local == 7, "a rebuilt `#scope_current` names the scope it is inserted into");
}

main :: () {
    check_scope_nodes();
    // Scope values.
    total := 4;

    bump();
    assert(total == 5, "assignment through a scope member");

    {
        inner := 7;
        assert(remember() == 7, "a scope passed on names the first caller");
    }

    // Caller scope.
    value := 23;

    assert(Add_Values() == 42, "the receiver sees both scopes");

    found := "a/b";

    assert(find("a/b") && !find("c"), "ordinary parameter before #scope_caller");

    // A macro declared inside a procedure reaches the caller's locals through a scope parameter.
    grid: [3][3] int;
    for i: 0..2 for j : 0..2 grid[i][j] = i * 3 + j;

    Report :: struct {
        error: string;
        count: int;
    }

    report: Report;

    record :: (message: string, c1 := #scope_caller) #expand {
        c1.report.error = message;
        c1.report.count += 1;
    }

    cell :: (i: int, j: int, scope := #scope_caller) -> int #expand {
        return scope.grid[i][j];
    }

    record("first");
    record("second");
    assert(report.error == "second" && report.count == 2 && cell(2, 1) == 7, "a local macro reads members and indexes through a scope");

    // Scope directives.
    label := "row";
    seen := 0;

    each_row(3, #code {
        seen += row + square;
        assert(label == "row", "the body sees the scope it was written in");
    });

    assert(seen == 0 + 0 + 1 + 1 + 2 + 4, "#scope_make and #scope_bind");

    here :: #scope_current;
    around :: #scope_parent(here);

    assert(around.main == main, "#scope_parent names the enclosing scope");
    assert(deeper(here) == "row", "a scope made inside the given one finds its names");

    {
        tag := "inner";
        assert(#scope_ident(tag).tag == "inner", "#scope_ident yields the scope that declares the name");
    }

    count := 0;

    twice_region(#code {
        defer,scope(#scope_current) count += 10;
        count += 1;
    });
    assert(count == 22, "a deferred statement runs when each insertion into the scope ends");

    // Inserting code.
    ring := Ring.{ values = .[10, 20, 30, 40], start = 2 };
    order := 0;
    sum := 0;

    for ring {
        order = order * 10 + it_index;
        sum += it;
    }

    assert(order == 123 && sum == 100, "for_expansion with iterators and body_scope");

    for value, position: ring {
        if position == 3 break;
        sum += value * position;
    }

    assert(sum == 100 + 40 * 1 + 10 * 2, "named iterators go through the same scopes");

    target := 0;

    assign_nine(#code {});
    assert(target == 9, "a Code parameter can be the target scope");

    // Polymorphic procedures: the scope is the instance's own.
    assert(poly_by_type(1) == 7 && poly_by_type(1.0) == 5, "a scope per instantiation");
    assert(poly_by_value(int, 1) == 101 && poly_by_value(float32, 2) == 102, "a scope per baked value");
    assert(poly_modify(1) == 9 && poly_modify("a") == 9, "a scope in a procedure with #modify");

    // Several macro levels.
    depth := 1;

    assert(level_1() == 1, "level 1 passes the caller on");
    assert(level_2() == 1001, "level 2 passes the caller on and defaults to its own");
    assert(level_3() == 1077, "an expansion inside a macro names that macro's body");

    // for_expansion.
    bag := Bag.{ count = 3 };

    depth = 10;
    bag_sum := 0;

    for bag bag_sum += sum_depth();

    assert(bag_sum == 33, "a loop body reads its caller's scope, not the for_expansion's");

    inner_sum := 0;

    for bag for bag inner_sum += sum_depth();

    assert(inner_sum == 99, "nested loops over the same type bind their own iterators");

    // Target scope against caller shadowing, several levels deep.
    x := 1;
    order_seen := 0;

    {
        here :: #scope_current;
        x := 2;

        {
            x := 3;

            insert_into(here, #code order_seen = order_seen * 10 + x);
            insert_into(#scope_current, #code order_seen = order_seen * 10 + x);
            insert_nested(here, here, #code order_seen = order_seen * 10 + x);
            insert_nested(#scope_current, here, #code order_seen = order_seen * 10 + x);
        }
    }

    assert(order_seen == 232232, "a target scope wins over the caller and over every macro level between");

    // Inserting through the scope and inserting inline agree when nothing is shadowed.
    inline_total := 0;
    scoped_total := 0;

    for 1..3 {
        #insert #code inline_total += it;
        #insert,scope() #code scoped_total += it;
    }

    assert(inline_total == 6 && scoped_total == inline_total, "scope() equals an inline insert without shadowing");

    // A deferred statement in inserted code runs when the insertion ends, once per insertion.
    log := 0;

    for 1..3 {
        insert_into(#scope_current, #code {
            defer log = log * 10 + 1;
            log = log * 10 + 2;
        });
    }

    assert(log == 212121, "defer in inserted code");

    // A procedure name may repeat across inserted strings when the parameter types differ.
    #insert "same :: (a: int) -> int { return 1; }";
    #insert "same :: (a: float) -> int { return 2; }";

    assert(same(1) == 1 && same(1.0) == 2, "inserted strings declare overloads");

    // A later binding of a name replaces the earlier one.
    q := 5;

    rebind();
    assert(q == 1, "a bound name replaces the same name already in the scope");

    print("ok\n");
}
