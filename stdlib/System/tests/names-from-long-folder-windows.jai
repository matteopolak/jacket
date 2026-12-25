// test: only(.WINDOWS) timeout(60)
// Names that are not paths (an account, a registry key, a thread) stay as written when the current folder is long.
// Ours: found by review of the module.
#import "Basic";
System :: #import "System";
Thread :: #import "Thread";
F :: #import "File";
Files :: #import "Extensions/File";
U :: #import "File_Utilities";
Windows_Api :: #import "internal/bindings/windows-api/kernel";
Text :: #import "internal/files/windows-text";

worker :: (thread: *Thread.Thread) -> s64 {
    return 0;
}

main :: () {
    name, named := System.get_username();

    assert(named);

    home, found := System.get_home_directory(name);

    assert(found);

    before := get_working_directory();
    top := tprint("%/jai-long-names", Files.temp_root());
    deep := top;

    // Long enough that any name beside it passes the 248 characters a path may have, short enough to enter.
    while deep.count < 230 deep = tprint("%/dddddddddddddddd", deep);

    assert(F.make_directory_if_it_does_not_exist(deep, recursive = true));
    assert(set_working_directory(deep));

    again, found_again := System.get_home_directory(name);

    assert(found_again && again == home, "% %", found_again, again);

    thread: Thread.Thread;

    assert(Thread.thread_init(*thread, worker, name = "a-thread-with-a-name-of-its-own"));

    described: *u16;

    assert(Windows_Api.GetThreadDescription(thread.windows_thread, *described) >= 0);

    length := 0;

    while described[length] length += 1;

    text, converted := Text.utf8_text(described, length);

    assert(converted && text == "a-thread-with-a-name-of-its-own", "%", text);

    Thread.thread_start(*thread);
    Thread.thread_is_done(*thread, -1);
    Thread.thread_deinit(*thread);

    assert(set_working_directory(before));
    assert(U.delete_directory_tree(top));
    print("ok\n");
}

//= stdout
//| ok
