// `instance-names.jai` with the instances made in the other order: an instance keeps its name.
#import "Basic";

twice :: (x: $T) -> T {
    print_stack_trace(context.stack_trace);
    return x + x;
}

main :: () {
    print("% %\n", twice(2.5), twice(1));
}
