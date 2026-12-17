#import "Basic";
D :: #import "Deep_Copy"(DC_DEBUG = true, DEBUG_PRINT = false);
Trace :: #import "internal/deep-copy-trace";

main :: () {
    D.helper_count = 17;
    value: s32 = 9;
    copy := D.Deep_Copy(*value, .{});

    assert(copy.* == 9 && D.helper_count > 17 && Trace.visit_depth == 0);
    free(copy);
    print("ok\n");
}

// Cites: [@jblow-2018-05-29-scope-speedup-part-3, 2:24:16]
//= stdout
//| ok
