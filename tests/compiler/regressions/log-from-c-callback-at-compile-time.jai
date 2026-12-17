// Ours: how jaic runs a C callback that logs while compile-time code is calling C
// At compile time, a callback that C calls may log through a logger that the code calling C set up: the logger's body
// has to be ready before C runs, since nothing can wait for a body inside the callback.
#import "Basic";

libc :: #system_library "libc";
qsort :: (base: *void, count: u64, size: u64, compare: (*void, *void) -> s32 #c_call) #foreign libc;

Lines :: struct {
    outer: #Context;
    count: int;
}

// Counts the lines, then hands each to the logger that was in place before.
count_then_forward :: (text: string, data: *void, info: Log_Info) {
    lines := cast(*Lines) data;
    lines.count += 1;
    outer := lines.outer;

    push_context outer {
        outer.logger(text, outer.logger_data, info);
    }
}

sorting_context: *#Context;

by_value :: (a: *void, b: *void) -> s32 #c_call {
    x, y := (cast(*s32) a).*, (cast(*s32) b).*;

    push_context sorting_context.* {
        log("compared % and %", x, y);
    }

    return cast(s32) (x > y) - cast(s32) (x < y);
}

sort_in_jai :: (xs: [] s32) {
    for i: 1..xs.count - 1 {
        j := i;
        while j > 0 && by_value(*xs[j - 1], *xs[j]) > 0 {
            xs[j - 1], xs[j] = xs[j], xs[j - 1];
            j -= 1;
        }
    }
}

sort_and_count :: () -> [3] s32, int {
    xs := s32.[3, 1, 2];
    lines := Lines.{ outer = context };

    push_context,defer_pop;
    context.logger = count_then_forward;
    context.logger_data = *lines;
    sorting_context = *context;

    if OS == .WASM sort_in_jai(xs);
    else qsort(xs.data, xs.count, size_of(s32), by_value);

    return xs, lines.count;
}

SORTED, LOGGED :: #run sort_and_count();

main :: () {
    assert(SORTED[0] == 1 && SORTED[1] == 2 && SORTED[2] == 3);
    assert(LOGGED > 0);
    print("ok\n");
}
