// The name a polymorph instance shows in a stack trace must not depend on how the compiler
// numbers procedures: each instance is numbered within its own procedure.
#import "Basic";

twice :: (x: $T) -> T {
    print_stack_trace(context.stack_trace);
    return x + x;
}

main :: () {
    print("% %\n", twice(1), twice(2.5));
}
