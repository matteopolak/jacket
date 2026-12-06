// A backticked push_context outside a macro is an error.
#import "Basic";

main :: () {
    ctx := context;
    `push_context, defer_pop ctx;
    print("done\n");
}
