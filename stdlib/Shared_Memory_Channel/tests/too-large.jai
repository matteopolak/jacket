// test: only(.LINUX)
// Ours: a region the shared-memory file system cannot hold is refused, and the name stays free.
#import "Basic";
C :: #import "Shared_Memory_Channel";
P :: #import "POSIX";

logged: int;

count_logger :: (message: string, data: *void, info: Log_Info) {
    logged += 1;
}

main :: () {
    name := sprint("too-large-%-channel", P.getpid());

    defer free(name);

    quiet := context;
    quiet.logger = count_logger;
    ok: bool;
    reader: C.Read_Channel;

    push_context quiet {
        ok, reader = C.reader_create_channel(name, 1 << 46);
    }

    assert(!ok && reader.header == null && logged == 1);

    ok, reader = C.reader_create_channel(name, 512);
    assert(ok);
    assert(C.reader_release_channel(*reader));
    print("ok\n");
}

//= stdout
//| ok
