// test: only(.LINUX)
// Ours: a name longer than Linux takes is cut to fit, on a character boundary, rather than dropped.
#import "Basic";
T :: #import "Thread";
P :: #import "POSIX";

warnings: int;

count_logger :: (message: string, data: *void, info: Log_Info) {
    warnings += 1;
}

read_name :: (thread: *T.Thread) -> s64 {
    name := cast(*[16] u8) thread.data;
    assert(pthread_getname_np(P.pthread_self(), name.data, 16) == 0);

    return 0;
}

name_of_thread_called :: (name: string) -> string {
    buffer := cast(*[16] u8) alloc(16,, temp);
    thread: T.Thread;
    thread.data = buffer;
    assert(T.thread_init(*thread, read_name, name = name));
    T.thread_start(*thread);
    assert(T.thread_is_done(*thread, -1));
    T.thread_deinit(*thread);

    return to_string(buffer.data);
}

main :: () {
    counting := context;
    counting.logger = count_logger;

    push_context counting {
        assert(name_of_thread_called("short") == "short");
        assert(name_of_thread_called("texture-loader-thread") == "texture-loader-");
        // The two bytes of "é" straddle the limit.
        assert(name_of_thread_called("fourteen-bytesé-more") == "fourteen-bytes");
    }

    assert(warnings == 0);
    print("ok\n");
}

libc :: #system_library "libc"; @native(external)
pthread_getname_np :: (thread: P.pthread_t, name: *u8, size: u64) -> s32 #foreign libc;

//= stdout
//| ok
