// Open files you read and write in pieces, and whole files in one call.

// Opens `path`. A stream you open must be closed with `close`.
//
// ```jai
// folder := make_temp_dir("jai-doc-open-");
// defer remove_temp_dir(*folder);
// path := join(folder.path, "a.bin");
//
// stream, failure := open(path, .REPLACE);
// assert(!failed(failure));
// assert(!failed(write_string(*stream, "abc")));
// assert(!failed(close(*stream)));
//
// _, missing := open(join(folder.path, "nothing"), .READ);
// assert(missing.error == .NOT_FOUND);
// ```
open :: (path: string, mode := Open_Mode.READ) -> Stream, Fs_Failure {
    if path.count == 0 return .{}, .{ .INVALID, 0, path };

    handle, failure := sys_open(path, mode);

    if failed(failure) return .{}, failure;

    stream: Stream;
    stream.handle = handle;
    stream.readable = mode == .READ || mode == .READ_WRITE;
    stream.writable = mode != .READ;
    stream.appending = mode == .APPEND;

    return stream, .{};
}

// The program's standard input, to read what is typed at the keyboard or piped in, with `read_line` or `read`. It
// fails with `UNSUPPORTED` on wasm and `NOT_FOUND` when the program has no standard input (a Windows program without
// a console). Text is UTF-8, also from a Windows console, where Ctrl+Z at the start of a line ends the input.
// `close` leaves the program's standard input open. The stream takes no more from the system than it returns, so a
// program started afterwards reads on from there. Do not mix it with other readers of standard input, such as the C
// library's `scanf`.
//
// ```jai
// input, failure := standard_input();
// if !failed(failure) {
//     name, ok := read_line(*input);
//     if ok print("Hello, %.\n", name);
// }
// ```
standard_input :: () -> Stream, Fs_Failure {
    handle, failure := sys_standard_input();

    if failed(failure) return .{}, failure;

    stream: Stream;
    stream.handle = handle;
    stream.readable = true;
    stream.is_standard_input = true;

    return stream, .{};
}

// Flushes and closes `stream` and leaves it closed. Closing a closed stream does nothing and succeeds. The stream is
// closed even when this reports a failure, which then means some bytes did not reach the system.
close :: (stream: *Stream) -> Fs_Failure {
    if !stream.handle return .{};

    unlocked: Fs_Failure;

    // Closing alone is not enough: a program that is just starting can hold a copy of the file for a moment, and the
    // lock lasts as long as any copy.
    #if OS != .WASM if stream.locked unlocked = unlock(stream);

    handle := stream.handle;
    standard := stream.is_standard_input;

    stream.* = .{};

    if standard return .{};

    closed := sys_close(handle);

    return ifx failed(unlocked) then unlocked else closed;
}

// Reads up to `into.count` bytes at the position and returns how many it got. 0 means the end of the file (or that
// `into` is empty). A short count is not an error: ask again.
read :: (stream: *Stream, into: [] u8) -> s64, Fs_Failure {
    if !stream.handle || !stream.readable return 0, .{ .INVALID, 0, "" };
    if into.count == 0 return 0, .{};

    if stream.is_standard_input return sys_read_standard_input(into.data, into.count);

    before_read(stream);

    return sys_read(stream.handle, into.data, into.count);
}

// Fills `into` or fails with `SHORT`.
read_exact :: (stream: *Stream, into: [] u8) -> Fs_Failure {
    got, failure := read(stream, into);

    if failed(failure) return failure;
    if got < into.count return .{ .SHORT, 0, "" };

    return .{};
}

// Reads up to `into.count` bytes starting at `offset`, then puts the position back. Use it to read from several places
// of one open file.
read_at :: (stream: *Stream, into: [] u8, offset: s64) -> s64, Fs_Failure {
    if offset < 0 return 0, .{ .INVALID, 0, "" };

    saved, failure := seek(stream, 0, .CURRENT);

    if failed(failure) return 0, failure;

    _, failure = seek(stream, offset, .START);

    if failed(failure) return 0, failure;

    got, read_failure := read(stream, into);
    _, restore := seek(stream, saved, .START);

    if failed(read_failure) return got, read_failure;

    return got, restore;
}

// Writes all of `data` at the position (at the end for a stream opened with `.APPEND`).
write :: (stream: *Stream, data: [] u8) -> Fs_Failure {
    if !stream.handle || !stream.writable return .{ .INVALID, 0, "" };

    before_write(stream);

    return sys_write(stream.handle, data.data, data.count);
}

// `write` of the bytes of `text`.
//
// ```jai
// folder := make_temp_dir("jai-doc-write-");
// defer remove_temp_dir(*folder);
//
// stream, _ := open(join(folder.path, "a.txt"), .REPLACE);
// defer close(*stream);
// assert(!failed(write(*stream, "abc")));
// ```
write :: (stream: *Stream, text: string) -> Fs_Failure {
    return write_string(stream, text);
}

// Writes all of `text`. (`write_text` is the whole-file form.)
write_string :: (stream: *Stream, text: string) -> Fs_Failure {
    if !stream.handle || !stream.writable return .{ .INVALID, 0, "" };

    before_write(stream);

    return sys_write(stream.handle, text.data, text.count);
}

// Moves the position by `offset` counted `from` the start, the current position or the end, and returns the new
// position. A position past the end is allowed: a write there leaves zeros in between.
seek :: (stream: *Stream, offset: s64, from: Seek_From) -> s64, Fs_Failure {
    if !stream.handle return -1, .{ .INVALID, 0, "" };
    if stream.is_standard_input return -1, .{ .UNSUPPORTED, 0, "" };

    stream.last_was_write = false;

    return sys_seek(stream.handle, offset, from);
}

// The position, in bytes from the start.
position :: (stream: *Stream) -> s64, Fs_Failure {
    return seek(stream, 0, .CURRENT);
}

// The length of the file, counting bytes written but not yet flushed. The position does not move.
size :: (stream: *Stream) -> s64, Fs_Failure {
    saved, failure := seek(stream, 0, .CURRENT);

    if failed(failure) return 0, failure;

    length, end_failure := seek(stream, 0, .END);
    _, restore := seek(stream, saved, .START);

    if failed(end_failure) return 0, end_failure;

    return length, restore;
}

// Sets the length of the file to `length`. A shorter length drops the tail; a longer one adds zeros. Bytes written but
// not flushed are written first, so they count. The position does not move, so a write after cutting below the
// position leaves a gap of zeros. The stream must be open for writing.
//
// ```jai
// folder := make_temp_dir("jai-doc-truncate-");
// defer remove_temp_dir(*folder);
//
// stream, _ := open(join(folder.path, "t.bin"), .REPLACE);
// defer close(*stream);
// assert(!failed(write_string(*stream, "hello world")));
// assert(!failed(truncate(*stream, 5)));
// assert(size(*stream) == 5);
// assert(!failed(truncate(*stream, 8)));
// assert(size(*stream) == 8);
// ```
truncate :: (stream: *Stream, length: s64) -> Fs_Failure {
    if !stream.handle || !stream.writable || length < 0 return .{ .INVALID, 0, "" };

    return sys_truncate(stream.handle, length);
}

// Hands buffered bytes to the system, so other readers of the file see them. They are not yet safe from a power cut: that
// is `sync`.
flush :: (stream: *Stream) -> Fs_Failure {
    if !stream.handle return .{ .INVALID, 0, "" };
    if stream.is_standard_input return .{};

    return sys_flush(stream.handle);
}

// Asks the device to keep every byte written so far (`fsync`, or `FlushFileBuffers` on Windows). When it succeeds the
// bytes survive a power cut. A new file also needs `sync_directory` on its folder for the name to survive. Some devices
// report success without writing; nothing here can see that.
sync :: (stream: *Stream) -> Fs_Failure {
    if !stream.handle return .{ .INVALID, 0, "" };
    if stream.is_standard_input return .{ .UNSUPPORTED, 0, "" };

    // Windows flushes only a handle that can write; a stream opened to read has nothing of its own to flush.
    #if OS == .WINDOWS {
        if !stream.writable return .{};
    }

    return sys_sync(stream.handle);
}

// Makes the names in the folder `path` durable: call it after creating, renaming or removing a file you must not lose.
// On Windows renames are written through already, and this only checks that the folder exists.
sync_directory :: (path: string) -> Fs_Failure {
    return sys_sync_dir(path);
}

// Reads the next line, without its `\n` or `\r\n`, as a string in temporary storage. The second result is false at the
// end of the file; a last line with no newline is still returned. A failure ends the lines too: check `failure` after.
read_line :: (stream: *Stream, failure: *Fs_Failure = null) -> string, bool {
    line: [..] u8;
    byte: [1] u8;
    seen := false;

    while true {
        got, problem := read(stream, byte);

        if failed(problem) {
            if failure failure.* = problem;

            return "", false;
        }

        if got == 0 break;

        seen = true;

        if byte[0] == #char "\n" break;

        array_add(*line, byte[0],, temp);
    }

    if !seen return "", false;

    if line.count > 0 && line[line.count - 1] == #char "\r" line.count -= 1;

    result: string;
    result.data = line.data;
    result.count = line.count;

    return result, true;
}

// The whole file `path`, from `context.allocator`; free it with `free`. Fails with `TOO_LARGE`, reading nothing more,
// when the file is longer than `max_size`.
//
// ```jai
// folder := make_temp_dir("jai-doc-read-all-");
// defer remove_temp_dir(*folder);
// path := join(folder.path, "a.bin");
//
// assert(!failed(write_all(path, u8.[1, 2, 3])));
// bytes, failure := read_all(path);
// defer free(bytes.data);
// assert(!failed(failure) && bytes.count == 3 && bytes[2] == 3);
//
// _, too_big := read_all(path, max_size = 2);
// assert(too_big.error == .TOO_LARGE);
// ```
read_all :: (path: string, max_size := 1 << 30) -> [] u8, Fs_Failure {
    stream, failure := open(path, .READ);

    if failed(failure) return .[], failure;

    defer close(*stream);

    info, stat_failure := sys_stat(path, true);

    if !failed(stat_failure) && info.kind == .DIRECTORY return .[], .{ .IS_A_DIRECTORY, 0, path };

    // The size from the system is only a guess for the first allocation: files such as those under /proc report 0.
    // One byte more than allowed tells a file that is too long from one that just fits.
    most := ifx max_size == 0x7fff_ffff_ffff_ffff then max_size else max_size + 1;
    capacity := max(min(info.size + 1, most), 64);
    data := cast(*u8) alloc(capacity);

    if !data return .[], .{ .OUT_OF_MEMORY, 0, path };

    count := 0;

    while true {
        if count == capacity {
            capacity = min(capacity * 2, most);
            grown := cast(*u8) realloc(data, capacity, count);

            if !grown {
                free(data);

                return .[], .{ .OUT_OF_MEMORY, 0, path };
            }

            data = grown;
        }

        room: [] u8;
        room.data = data + count;
        room.count = capacity - count;

        got, read_failure := read(*stream, room);

        if failed(read_failure) {
            free(data);

            read_failure.path = path;

            return .[], read_failure;
        }

        if got == 0 break;

        count += got;

        if count > max_size {
            free(data);

            return .[], .{ .TOO_LARGE, 0, path };
        }
    }

    result: [] u8;
    result.data = data;
    result.count = count;

    return result, .{};
}

// The whole file `path` as a string, from `context.allocator`; free it with `free`. The bytes are not checked for UTF-8
// and a byte order mark is kept: `strip_bom` removes one.
read_text :: (path: string, max_size := 1 << 30) -> string, Fs_Failure {
    bytes, failure := read_all(path, max_size);

    if failed(failure) return "", failure;

    result: string;
    result.data = bytes.data;
    result.count = bytes.count;

    return result, .{};
}

// `text` without a leading UTF-8 byte order mark. The result points into `text`.
//
// ```jai
// assert(strip_bom("\xEF\xBB\xBFhi") == "hi");
// assert(strip_bom("hi") == "hi");
// ```
strip_bom :: (text: string) -> string {
    if text.count >= 3 && text[0] == 0xEF && text[1] == 0xBB && text[2] == 0xBF return slice(text, 3, text.count - 3);

    return text;
}

// The lines of the file `path` as strings without terminators (`\n` or `\r\n`), pointing into one block. Free with
// `free_lines`. A file that ends with a newline has no empty last line.
//
// ```jai
// folder := make_temp_dir("jai-doc-lines-");
// defer remove_temp_dir(*folder);
// path := join(folder.path, "l.txt");
//
// assert(!failed(write_text(path, "a\r\nb\n\nc")));
// lines, failure := read_lines(path);
// defer free_lines(lines);
// assert(!failed(failure) && lines.count == 4 && lines[0] == "a" && lines[2] == "" && lines[3] == "c");
// ```
read_lines :: (path: string) -> [] string, Fs_Failure {
    text, failure := read_text(path);

    if failed(failure) return .[], failure;

    lines: [..] string;
    start := 0;
    at := 0;

    while at < text.count {
        if text[at] == #char "\n" {
            end := at;

            if end > start && text[end - 1] == #char "\r" end -= 1;

            array_add(*lines, slice(text, start, end - start));
            start = at + 1;
        }

        at += 1;
    }

    if start < text.count array_add(*lines, slice(text, start, text.count - start));

    if lines.count == 0 {
        free(text);
        return .[], .{};
    }

    return lines, .{};
}

// Frees what `read_lines` returned.
free_lines :: (lines: [] string) {
    if lines.count == 0 return;

    free(lines[0].data);
    array_free(lines);
}

// Writes the bytes `data` to the file `path`. `mode` says how: the default replaces the file atomically (see
// `Write_Mode`). With `.REPLACE` a failure leaves the old file as it was.
//
// A symbolic link at `path` stays in every mode, and the file it leads to is written, created when nothing is there.
// Links that lead back to themselves fail with `LOOP`.
//
// ```jai
// folder := make_temp_dir("jai-doc-write-all-");
// defer remove_temp_dir(*folder);
// path := join(folder.path, "w.txt");
//
// assert(!failed(write_text(path, "old")));
// assert(!failed(write_text(path, "new")));
// assert(!failed(write_text(path, "+more", .APPEND)));
// text, _ := read_text(path);
// defer free(text);
// assert(text == "new+more");
//
// assert(write_text(path, "x", .CREATE_NEW).error == .EXISTS);
// ```
write_all :: (path: string, data: [] u8, mode := Write_Mode.REPLACE) -> Fs_Failure {
    return store_bytes(path, data.data, data.count, mode);
}

// As `write_all`, for text.
write_text :: (path: string, text: string, mode := Write_Mode.REPLACE) -> Fs_Failure {
    return store_bytes(path, text.data, text.count, mode);
}

// Writes the content of `builder` to `path` as `write_all` does, and resets the builder.
write_builder :: (path: string, builder: *String_Builder, mode := Write_Mode.REPLACE) -> Fs_Failure {
    text := builder_to_string(builder);

    defer free(text);

    return store_bytes(path, text.data, text.count, mode);
}

#scope_file

before_read :: (stream: *Stream) {
    if stream.readable && stream.writable && stream.last_was_write {
        sys_seek(stream.handle, 0, .CURRENT);
        stream.last_was_write = false;
    }
}

before_write :: (stream: *Stream) {
    if stream.readable && stream.writable && !stream.last_was_write sys_seek(stream.handle, 0, .CURRENT);

    stream.last_was_write = true;
}

store_bytes :: (path: string, data: *void, count: s64, mode: Write_Mode) -> Fs_Failure {
    if path.count == 0 return .{ .INVALID, 0, path };

    if mode == .REPLACE return write_replacing(path, data, count);

    open_mode := Open_Mode.REPLACE;

    if mode == .APPEND open_mode = .APPEND;
    if mode == .CREATE_NEW open_mode = .CREATE_NEW;

    stream, failure := open(path, open_mode);

    if failed(failure) return failure;

    write_failure := sys_write(stream.handle, data, count);
    close_failure := close(*stream);

    if failed(write_failure) {
        write_failure.path = path;
        return write_failure;
    }

    close_failure.path = path;

    return close_failure;
}

// Writes `target.partN` beside the target, syncs it and renames it over. The partial file is removed on failure. The
// target is `path`, or what the links at `path` lead to: renaming over a link would put a file in its place.
write_replacing :: (path: string, data: *void, count: s64) -> Fs_Failure {
    target, link_failure := resolve_links(path);

    if failed(link_failure) {
        link_failure.path = path;
        return link_failure;
    }

    info, stat_failure := sys_stat(target, true);

    if !failed(stat_failure) && info.kind == .DIRECTORY return .{ .IS_A_DIRECTORY, 0, path };

    // Over a file, the new one starts closed to others and then takes the old one's permissions, before any byte of
    // the content is in it. Windows has only the read-only flag, which stops the rename.
    keep := false;

    #if OS != .WINDOWS && OS != .WASM {
        keep = !failed(stat_failure);
    }

    beside := tprint("%.part%", target, temp_suffix());
    handle, failure := sys_create_exclusive(beside, keep);

    if failed(failure) {
        failure.path = path;
        return failure;
    }

    stream: Stream;
    stream.handle = handle;
    stream.writable = true;

    problem: Fs_Failure;

    #if OS != .WINDOWS && OS != .WASM {
        if keep problem = sys_set_permissions(beside, info.permissions & 0x1FF);
    }

    if !failed(problem) problem = sys_write(handle, data, count);
    if !failed(problem) problem = sys_sync(handle);

    close_problem := close(*stream);

    if !failed(problem) problem = close_problem;

    if !failed(problem) problem = sys_rename(beside, target);

    if failed(problem) {
        sys_remove_file(beside);
        problem.path = path;

        return problem;
    }

    return .{};
}
