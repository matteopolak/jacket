// The nodes of `code_of(f)` have the types of f's own locals, whether f is a file's procedure
// or a local one.
// Ours: a coroutine library that rebuilds a procedure from these types.
#import "Basic";
#import "Compiler";

outer :: () -> int {
    count := 2;
    total := count + 1;
    return total * count;
}

check :: ($code: Code, wanted: [] string) {
    _, nodes := compiler_get_nodes(code);
    seen := 0;

    for nodes {
        if it.kind != .DECLARATION continue;

        declaration := cast(*Code_Declaration) it;

        for name: wanted if declaration.name == name {
            assert(declaration.type == type_info(int), "`%` has no type", name);
            seen += 1;
        }
    }

    assert(seen == wanted.count, "% of % declarations", seen, wanted.count);
}

main :: () {
    local :: () -> int {
        value := 2;

        if value < 3 {
            inner := value;
            value = inner;
        }

        return value;
    }

    local();
    outer();

    OF_LOCAL :: code_of(local);
    OF_OUTER :: code_of(outer);

    #run check(OF_LOCAL, .["value", "inner"]);
    #run check(OF_OUTER, .["count", "total"]);
}
