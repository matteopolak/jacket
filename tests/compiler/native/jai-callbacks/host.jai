// Ours: procedure values crossing between jaic-built programs, libraries and the interpreter
// Procedure values crossing between a program and a library both built from Jai: the program's
// procedures called by the library (from a struct, the context and another thread), and the
// library's called by the program. The output is the same under `jaic -interp` and natively.
#import "Basic";
#import "Thread";
#load "shared.jai";

plugin :: #library "libplugin";

plugin_fill :: (ops: *Ops) #foreign plugin;
plugin_check :: (ops: *Ops, caller: *#Context, out: *string) #foreign plugin;
plugin_check_on_thread :: (ops: *Ops, caller: *#Context, out: *string) #foreign plugin;
plugin_notify_later :: (done: (value: s64), caller: *#Context) #foreign plugin;
plugin_join :: () #foreign plugin;
plugin_echo :: (value: *void) -> *void #foreign plugin;

notified: Semaphore;
notified_value: s64;

notify :: (value: s64) {
    notified_value = value;
    signal(*notified);
}

global_ops: Ops;

main :: () {
    mine: Ops;

    fill(*mine);
    theirs: Ops;

    plugin_fill(*theirs);

    program_context := context;
    out: string;

    plugin_check(*mine, *program_context, *out);
    print("the library calls the program\n%", out);
    called := check(*theirs);

    defer free(called.data);
    print("the program calls the library\n%", called);
    plugin_check_on_thread(*mine, *program_context, *out);
    print("a thread of the library calls the program\n%", out);

    // The program waits in Jai code for a thread it did not start.
    init(*notified);
    plugin_notify_later(notify, *program_context);
    wait_for(*notified);
    plugin_join();
    print("notified %\n", notified_value);

    echoed := cast(type_of(mine.pair)) plugin_echo(cast(*void) mine.pair);
    half, rest := echoed(9);

    print("echo % % %\n", echoed == mine.pair, half, rest);
}
