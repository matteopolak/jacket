// test: only(.LINUX) serial
// Ours: the lists of windows outlive the caller's allocator. A program may create a window with temporary storage as its
// allocator, and that storage is somebody else's after the next reset.
#import "Basic";
#import "Window_Creation";
#import "Input";
Simp :: #import "Simp";

SIZE :: 20000;

main :: () {
    first := with_temporary_allocator("first");

    reset_temporary_storage();
    mine := cast(*u8) talloc(SIZE);

    memset(mine, 0xee, SIZE);
    second := with_temporary_allocator("second");

    Simp.enable_window(first);
    for 0..SIZE - 1 assert(mine[it] == 0xee, "byte % of the caller's storage was written", it);

    // Only the first window's entry was removed.
    Simp.disable_window(second);
    Simp.enable_window(second);
    update_window_events();
    print("ok\n");
}

with_temporary_allocator :: (name: string) -> Window_Type {
    push_allocator(temp);
    window := create_window(200, 150, name);

    Simp.disable_window(window);

    return window;
}

#import "Window_Type";

//= stdout
//| ok
