// A pushed value must be a context.
#import "Basic";

main :: () {
    push_context 5 {
        print("inside\n");
    }
}
