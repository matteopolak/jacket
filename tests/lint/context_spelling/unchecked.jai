#import "Basic";

// No `main` reaches `prepare`, so the compiler never checks its body: the `Context` there is
// the type this file declares, though nothing resolved it.
Context :: struct {
    id: int;
}

prepare :: () -> *Context {
    value: Context;
    return *value;
}
