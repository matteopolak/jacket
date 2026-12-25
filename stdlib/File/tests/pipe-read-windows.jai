// test: only(.WINDOWS) timeout(60)
// `file_read` on a pipe keeps reading until the count is met or the writer closes, as it does on a file.
// Ours: found by review of the module.
#import "Basic";
#import "File";
Thread :: #import "Thread";
Windows_Api :: #import "internal/bindings/windows-api/kernel";

write_in_two_parts :: (thread: *Thread.Thread) -> s64 {
    handle := cast(*Windows_Api.HANDLE) thread.data;
    written: u32;

    Windows_Api.WriteFile(handle.*, "abc".data, 3, *written, null);
    sleep_milliseconds(100);
    Windows_Api.WriteFile(handle.*, "def".data, 3, *written, null);
    Windows_Api.CloseHandle(handle.*);

    return 0;
}

main :: () {
    read, write: Windows_Api.HANDLE;

    assert(Windows_Api.CreatePipe(*read, *write, null, 0) != 0);

    thread: Thread.Thread;

    assert(Thread.thread_init(*thread, write_in_two_parts));
    thread.data = *write;
    Thread.thread_start(*thread);

    file: File;

    file.handle = read;

    buffer: [16] u8;
    success, count := file_read(file, buffer.data, buffer.count);

    print("% %\n", success, string.{ count, buffer.data });

    success, count = file_read(file, buffer.data, buffer.count);
    print("% %\n", success, count);

    Thread.thread_is_done(*thread, -1);
    Thread.thread_deinit(*thread);
    file_close(*file);
}

//= stdout
//| true abcdef
//| true 0
