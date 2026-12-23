// A procedure value converts to *void without a cast, as a looked-up one is returned.
//
// Ours: a procedure value converts as jaic converts a procedure's name.
#import "Basic";

callback :: () -> int #c_call {
    return 7;
}

Callback :: #type () -> int #c_call;

looked_up :: () -> Callback {
    return callback;
}

address :: () -> *void {
    found := looked_up();
    return found;
}

take :: (p: *void) -> *void {
    return p;
}

main :: () {
    value := looked_up();
    stored: *void = value;

    assert(stored == address() && take(value) == stored);
    back: Callback = stored;

    print("% %\n", back(), stored == cast(*void) callback);
}
