// Cites: [@nick-celestin-zizic/clay-jai, example/source/layout/desktop.jai:252]
// A `$` parameter whose default is a `#code` literal has type `Code`, so a call can pass it an expression that is no
// constant, by position or by name, and the macro inserts it where it asks.
#import "Basic";

shown := 0;

Mark :: (value: int) {
    shown += value;
}

Element :: (id: int, $children := #code,null) #expand {
    shown += id;

    #if children {
        #insert children;
    }
}

main :: () {
    Element(1);
    assert(shown == 1);

    Element(10, children = Mark(100));
    assert(shown == 111);

    Element(1000, Mark(10000));
    assert(shown == 11111);

    Element(100000, #code {
        Mark(1000000);
    });
    assert(shown == 1111111);

    pointer_overloads();
    print("ok\n");
}

// A parameter that is not baked and defaults to `#code` is a value: the overload beside it that takes a pointer still
// takes a pointer argument.
Place :: (text: string, id: int, optional := #code,null, location := #caller_location) -> int {
    return 1;
}

Place :: (text: string, id: int, target: *int) -> int {
    return 2;
}

pointer_overloads :: () {
    value: int;
    assert(Place("a", 1, *value) == 2);
    assert(Place("a", 1) == 1);
}
