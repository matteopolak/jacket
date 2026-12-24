// Ours: the debug information jaic writes for the hidden `context`. Keep line numbers stable
// (crates/jaic-cli/tests/debug_info/context.rs sets breakpoints by line).
#import "Basic";

#add_context depth: int = 1;

show :: () {
    outer := context.depth;
    changed := context;
    changed.depth = 2;
    push_context changed {
        print("% %\n", outer, context.depth);  // line 12
    }
    print("%\n", outer);  // line 14
}

leaf :: (x: int) -> int {
    return x + 1;  // line 18
}

main :: () {
    context.depth = 5;
    show();
    print("%\n", leaf(1));
}
