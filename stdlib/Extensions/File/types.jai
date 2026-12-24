// Why a call failed. `NONE` means it did not.
Fs_Error :: enum u8 {
    NONE;
    // Nothing is at the path (or a folder on the way is missing).
    NOT_FOUND;
    // Something is already there and the call does not replace it.
    EXISTS;
    // The system refused: permissions, a read-only volume, or a file in use.
    DENIED;
    // A folder to be removed still has something in it.
    NOT_EMPTY;
    // A part of the path that should be a folder is not.
    NOT_A_DIRECTORY;
    // A file was expected and the path is a folder.
    IS_A_DIRECTORY;
    // Too many links on the way, or a link cycle.
    LOOP;
    // A move between volumes where the system cannot do it in one step.
    CROSS_DEVICE;
    // The path or a name in it is too long.
    TOO_LONG;
    // The file is larger than the limit given to `read_all` or `read_text`.
    TOO_LARGE;
    // A read ended before it filled what `read_exact` asked for.
    SHORT;
    // A bad argument: an empty path, a negative length, a stream in the wrong direction.
    INVALID;
    // This target cannot do it (memory mapping on wasm).
    UNSUPPORTED;
    // Anything else; `code` has the system's number.
    OTHER;
    // There was no memory for what `read_all` or `read_text` was reading.
    OUT_OF_MEMORY;
}

// What a failing call returns. `error` is `.NONE` when the call worked. `code` is the system's number (`errno`, or
// `GetLastError` on Windows), 0 when there is none. `path` is the path the call was given; it is not copied, so it is
// valid as long as the argument was.
Fs_Failure :: struct {
    error: Fs_Error;
    code: s32;
    path: string;
}

// Whether `failure` holds an error.
failed :: (failure: Fs_Failure) -> bool {
    return failure.error != .NONE;
}

// A line for a log or a message, in temporary storage: `"NOT_FOUND: /tmp/x (system code 2)"`, or `"ok"`.
describe :: (failure: Fs_Failure) -> string {
    if failure.error == .NONE return "ok";

    text := tprint("%", failure.error);

    if failure.path.count text = tprint("%: %", text, failure.path);
    if failure.code != 0 text = tprint("% (system code %)", text, failure.code);

    return text;
}

// What a path names.
Kind :: enum u8 {
    FILE;
    DIRECTORY;
    // A symbolic link, when the call did not follow links.
    LINK;
    // A device, pipe, socket or anything else.
    OTHER;
}

// What the system knows about a path. `modified_ns` is the last change of the content, in nanoseconds since
// 1970-01-01 UTC; `size` is in bytes and is only meaningful for files.
Info :: struct {
    kind: Kind;
    size: s64;
    modified_ns: s64;
    // The permission bits, as `chmod` writes them (`0x1A4` is `0o644`). Windows has only a read-only flag, so it reports 0x124 for a
    // read-only file, 0x1B6 for any other and 0x1FF for a folder.
    permissions: u32;
}

// How `open` opens a file.
Open_Mode :: enum u8 {
    // Read an existing file.
    READ;
    // Create the file, or empty it when it exists, and write.
    REPLACE;
    // Create the file when missing and write at its end, whatever the position.
    APPEND;
    // Create the file and write; fail with `EXISTS` when something is there.
    CREATE_NEW;
    // Read and write an existing file without emptying it.
    READ_WRITE;
}

// How `write_all` and `write_text` put the bytes down.
Write_Mode :: enum u8 {
    // Write a new file beside the target, sync it, and rename it over the target. A reader finds the old content or the
    // new. The folder of the target must be writable. The target of a symbolic link is what the link leads to. Its permissions are kept.
    REPLACE;
    // Empty the target and write into it. A crash can leave it short; hard links and permissions of the target stay.
    IN_PLACE;
    // Add to the end, creating the file when missing.
    APPEND;
    // Create the file and fail with `EXISTS` when something is there.
    CREATE_NEW;
}

// Where `seek` counts from.
Seek_From :: enum u8 {
    START;
    CURRENT;
    END;
}

// An open file. Use it through the procedures below, and close it with `close`. The zero value is closed.
//
// Streams are buffered where the system's C library buffers: `flush` hands the bytes to the system, `sync` asks the
// device to keep them, and `close` does the first. A stream is for one thread at a time.
Stream :: struct {
    handle: *void;
    readable: bool;
    writable: bool;
    appending: bool;
    // The last use was a write, so a read must first reposition (the C library's rule for a stream used both ways).
    last_was_write: bool;
    // The program's standard input (`standard_input`): read straight from the system, and left open by `close`.
    is_standard_input: bool;
    // Whether the stream holds a lock (`lock`, `try_lock`), which `close` gives up.
    locked: bool;
}

// Whether `stream` is open.
is_open :: (stream: Stream) -> bool {
    return stream.handle != null;
}

// One item of a listing or a walk. The strings of a `walk` callback are valid only during the call; the ones `list`
// returns are freed with `free_entries`.
Entry :: struct {
    // Below the folder that was asked about, with `/`.
    path: string;
    // The last part of `path`.
    name: string;
    kind: Kind;
    // How many folders below the asked folder: 0 for a direct child.
    depth: s64;
}

// What a `walk` callback tells the walk to do next.
Walk_Step :: enum u8 {
    CONTINUE;
    // Do not go into this folder (for a file, the same as `CONTINUE`).
    SKIP;
    // End the walk now. The walk reports success.
    STOP;
}

// What to list. The zero value lists the files directly in a folder.
Walk_Options :: struct {
    // Go into sub-folders. Links to folders are listed and never entered.
    recursive := false;
    // Report files, and everything that is not a folder, links included.
    include_files := true;
    // Report folders too.
    include_directories := false;
    // Leave out files whose name starts with `.`.
    skip_hidden_files := false;
    // Leave out folders whose name starts with `.`, and everything in them.
    skip_hidden_directories := false;
    // With `list`, the most entries to return, 0 for no limit. A `walk` stops by returning `.STOP`.
    limit := 0;
}

// A whole file in memory, made by `map`. `data` is the bytes. Release it with `unmap`.
Mapping :: struct {
    data: [] u8;
    writable: bool;
    base: *void;
    length: s64;
}

// A temporary file made by `make_temp_file`: open for writing and reading, and removed by `remove_temp_file`.
Temp_File :: struct {
    path: string;
    stream: Stream;
}

// A temporary folder made by `make_temp_dir`, removed with everything in it by `remove_temp_dir`.
Temp_Dir :: struct {
    path: string;
}

// How much room a volume has, in bytes. `available` is what an ordinary program may still write, which is less than
// `free` where the system keeps a reserve for its administrator.
Space :: struct {
    total: u64;
    free: u64;
    available: u64;
}

// Who else may hold a lock on the same file at once.
Lock_Mode :: enum u8 {
    // Any number of streams share the file, and none writes under the lock.
    SHARED;
    // One stream holds the file alone.
    EXCLUSIVE;
}
