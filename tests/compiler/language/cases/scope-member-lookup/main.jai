#import "Basic";

LIMIT :: 100;

twice :: (x: int) -> int {
    return x * 2;
}

// Reads and writes names of the caller through its scope.
bump :: (caller := #scope_caller) #expand {
    total := 1000;
    caller.total += 1;
    print("total % limit % twice %\n", caller.total, caller.LIMIT, caller.twice(caller.total));
}

// Reads a name of the block the scope was taken in.
show :: (where: Scope) #expand {
    print("inner %\n", where.inner);
}

// Passes its caller's scope on to a second macro.
remember :: (here := #scope_caller) #expand {
    show(here);
}

main :: () {
    total := 4;

    bump();
    print("after %\n", total);

    {
        inner := 7;
        remember();
    }
}
