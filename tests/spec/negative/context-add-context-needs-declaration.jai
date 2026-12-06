// `#add_context` takes a declaration, not an arbitrary expression.
#import "Basic";

#add_context 42;

main :: () {
    print("%\n", context.allocator.proc != null);
}
