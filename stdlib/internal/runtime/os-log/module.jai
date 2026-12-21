// Writes text to the unified log, which `log stream` and Console show on iOS.
//
// `os_log` is a macro over `_os_log_impl`: the compiler lays out the message's arguments in a buffer, and the macro
// calls `_os_log_impl` with it. This module lays out the one argument it ever passes (a public C string) the same
// way, and finds both functions with `dlsym`, so no declaration of them is needed. The text goes in as an argument
// of the format `%{public}s`: a message's own text is never read as a format, and the log does not hide it.
#assert OS == .IOS, "internal/runtime/os-log writes to the unified log of iOS";

// How serious a message is. The log keeps `INFO` and `DEBUG` in memory only unless a tool asks for them.
Type :: enum u8 {
    DEFAULT :: 0x00;
    INFO :: 0x01;
    DEBUG :: 0x02;
    ERROR :: 0x10;
    FAULT :: 0x11;
}

// The log with a category in the subsystem `jai`, made once and kept: `os_log_create` returns the same object for
// the same pair, but each call looks it up.
Log :: struct {
    handle: *void;
}

// The log of `category`, or an empty log when the system's logging is not there.
open :: (category: *u8) -> Log #no_context {
    resolve();

    log: Log;

    if create log.handle = create("jai", category);

    return log;
}

// Writes the `count` bytes at `text` as one message of `type`. It does nothing when the log is empty.
write :: (log: Log, type: Type, text: *u8, count: s64) #no_context {
    if !log.handle || !impl || !image return;

    // The longest message the log keeps whole is shorter than this; the rest is cut.
    LIMIT :: 1024;
    line: [LIMIT + 1] u8;
    length := count;

    if length > LIMIT length = LIMIT;

    c_memmove(line.data, text, cast(u64) length);

    line[length] = 0;

    // The summary byte says the message has a non-scalar argument; then the argument count; then the argument as a
    // descriptor (public, a string), its size, and its bytes (the string's address).
    buffer: [12] u8;
    pointer: *u8 = line.data;

    buffer[0] = 0x02;
    buffer[1] = 0x01;
    buffer[2] = 0x22;
    buffer[3] = 0x08;

    c_memmove(buffer.data + 4, *pointer, 8);

    impl(image, log.handle, cast(u8) type, "%{public}s", buffer.data, 12);
}

#scope_file

#import "internal/libc";

Create :: #type (subsystem: *u8, category: *u8) -> *void #c_call;
Impl :: #type (dso: *void, log: *void, type: u8, format: *u8, buffer: *u8, size: u32) #c_call;

create: Create;
impl: Impl;
// The image the program's code is in, which the log reads the message's strings from.
image: *void;

Dynamic :: #import "internal/bindings/posix/dynamic-loading";

resolve :: () #no_context {
    if create return;

    info: Dynamic.Dl_info;

    if Dynamic.dladdr(cast(*void) resolve, *info) == 0 return;

    image = info.dli_fbase;
    impl = cast(Impl) Dynamic.dlsym(Dynamic.RTLD_DEFAULT, "_os_log_impl");
    create = cast(Create) Dynamic.dlsym(Dynamic.RTLD_DEFAULT, "os_log_create");
}
