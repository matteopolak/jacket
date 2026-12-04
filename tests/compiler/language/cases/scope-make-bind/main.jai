#import "Basic";

// Runs `body` once per row with `row` and `square` visible to it, in a scope of their own
// placed between the body and the scope it was written in.
each_row :: (rows: int, body: Code) #expand {
    names :: #scope_make(#scope_parent(body));
    inner :: #scope_make(names);

    for row: 0..rows - 1 {
        square := row * row;
        #scope_bind(names)(row, square);
        #insert,scope(inner) body;
    }
}

// A name bound into a scope is found from scopes made inside it.
deeper :: (s: Scope) #expand {
    below :: #scope_make(s);
    print("deeper %\n", below.label);
}

// Cleanup deferred to a made scope runs when each insertion into it ends.
twice :: (body: Code) #expand {
    region :: #scope_make(#scope_parent(body));

    for 1..2 {
        #insert,scope(region) body;
        print("|");
    }
}

main :: () {
    label := "row";

    each_row(3, #code {
        print("% % -> %\n", label, row, square);
    });

    here :: #scope_current;
    around :: #scope_parent(here);

    print("here % around %\n", here.label, around.main == main);
    deeper(here);

    // The scope that declares `tag` is this block's, not `main`'s.
    {
        tag := "inner";
        print("ident %\n", #scope_ident(tag).tag);
    }

    twice(#code defer,scope(#scope_current) print(")"));
    print("\n");
}
