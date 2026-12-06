// Conformance for docs/language/scope-values.md.
#import "Basic";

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

main :: () {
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

    print("ok\n");
}
