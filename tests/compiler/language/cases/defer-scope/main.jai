#import "Basic";

depth := 0;

// Raises `depth` until the end of the caller's block.
enter :: (caller := #scope_caller) #expand {
    depth += 1;
    defer,scope(caller) depth -= 1;
}

// Prints a line when the caller's block ends, from a block deferred there.
announce :: (label: string, caller := #scope_caller) #expand {
    defer,scope(caller) {
        print("leaving % at depth %\n", label, depth);
    }
}

// Pushes a context for the rest of the caller's block.
quiet :: (caller := #scope_caller) #expand {
    next := context;
    next.print_style.default_format_int.minimum_digits = 3;
    push_context,defer_pop(caller) next;
}

main :: () {
    {
        announce("outer");
        enter();

        {
            enter();
            print("inner %\n", depth);
        }

        print("outer %\n", depth);
    }

    print("after %\n", depth);

    x := 3;
    if x > 1 {
        defer,scope(#scope_ident(x)) print("x's block ends\n");
        print("in the if\n");
    }

    print("after the if\n");

    {
        quiet();
        print("padded %\n", 7);
    }

    print("plain %\n", 7);
}
