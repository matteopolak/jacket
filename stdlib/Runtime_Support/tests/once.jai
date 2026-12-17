main :: () {
    state: s32;
    count: s64;

    one_time_init(*state, #code {
        count += 1;
    });
    one_time_init(*state, #code {
        count += 10;
    });
    if count != 1 debug_break();

    write_string("ok\n");
}

// Cites: [@jblow-stream-2025-02-24-christmas-compiler-cleanup-club, 2:08:19], [@clorl/chai-8, main.jai:475]
//= stdout
//| ok
//= stderr
