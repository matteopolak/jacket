#if OS == .WINDOWS #load "native-windows.jai";
else #load "native-unix.jai";

#import "Basic";

// Whether `map_entire_file_start` maps the file into memory (Windows) or reads it into allocated memory (every other target).
// Sources: [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:09:11], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:52:42]
USE_MAP_FILE :: OS == .WINDOWS;

// A switch kept for programs that mention it; it is always `false` and nothing in the module reads it.
// Sources: [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:09:11], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:27]
STORE_MAPPED_FILENAMES :: false;

// The largest `s64`, kept for programs that compare against it. No procedure of this module returns it. Unix targets only.
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:04:00], [@gmoshkin/dotfiles, jai/modules/My_File.jai:125]
#if OS_IS_UNIX DUMB_LINUX_FAILURE_NUMBER :: 0x7fffffffffffffff;

// A whole file's bytes, as `map_entire_file_start` returns them: `data` is the content, and `map_entire_file_end` gives it back.
//
// On Windows the bytes are a read-only view of the file (`map_info` holds the mapping) and writing to them faults;
// elsewhere they are a copy in memory from `context.allocator`. Code should treat `data` as read-only on both.
// Sources: [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:09:11], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:27]
Map_File_Info :: struct {
    data: string;
    #if USE_MAP_FILE map_info: View.File_View;
}

// The current position of `file` as `(success, position)`.
//
// The same answer as `file_current_position`, with the two results in the other order: that one returns the
// position first. Both orders are kept because programs rely on each.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-tell.bin", base);
// defer file_delete(path);
// assert(write_entire_file(path, "abc"));
// file, ok := file_open(path);
// assert(ok);
// defer file_close(*file);
// success, position := file_tell(file);
// assert(success && position == 0);
// ```
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:04:00], [@jblow-stream-2022-03-15-woke-up-way-too-early, 0:20:05], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03]
file_tell :: (file: File) -> (success: bool, position: s64) {
    position, ok := file_current_position(file);
    return ok, position;
}

// Writes all of `data` to `file`. Returns `false` when the file is not open or the write fails or stops short.
//
// An empty string succeeds without touching the file. After a failure part of the data may have been written.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-write-string.bin", base);
// defer file_delete(path);
// file, ok := file_open(path, for_writing = true);
// assert(ok);
// assert(file_write(*file, "hello "));
// assert(file_write(*file, "world"));
// file_close(*file);
// text, read_ok := read_entire_file(path);
// assert(read_ok && text == "hello world");
// free(text);
// ```
// Sources: [@chowdhury-dsp/wdf_compiler, compiler/netlist_converter_standalone.jai:69], [@demonkingswarn/stream-timer, modules/Qrencode/module.jai:9], [@ivo-balbaert/the_way_to_jai, examples/27/27.1_working_with_files.jai:53]
file_write :: inline (file: *File, data: string) -> bool {
    return file_write(file, data.data, data.count);
}

// Writes the content of `builder` to `file`, then resets the builder unless `do_reset` is `false`.
//
// Returns `false` when the builder has failed or a write fails; an empty builder succeeds. The builder is reset even
// on failure, and it is still the caller's to free with `free_buffers`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-write-builder.bin", base);
// defer file_delete(path);
// builder: String_Builder;
// print_to_builder(*builder, "%-%", 1, 2);
// file, ok := file_open(path, for_writing = true);
// assert(ok);
// assert(file_write(*file, *builder));
// file_close(*file);
// free_buffers(*builder);
// text, read_ok := read_entire_file(path);
// assert(read_ok && text == "1-2");
// free(text);
// ```
// Sources: [@chowdhury-dsp/wdf_compiler, compiler/netlist_converter_standalone.jai:69], [@demonkingswarn/stream-timer, modules/Qrencode/module.jai:9], [@ivo-balbaert/the_way_to_jai, examples/27/27.1_working_with_files.jai:53]
file_write :: (file: *File, builder: *String_Builder, do_reset := true) -> bool {
    defer {
        if do_reset reset(builder);
    }

    if builder.failed return false;
    if !builder.initialized return true;

    buffer := get_base_buffer(builder);
    while buffer {
        if !file_write(file, get_buffer_data(buffer), buffer.count) return false;
        buffer = buffer.next;
    }

    return true;
}

// Reads the rest of an open file, from its current position to its end, into a new string.
//
// Returns `("", false)` when the position or length cannot be read, the position is past the end, memory runs out,
// or the read fails. With `zero_terminated`, one extra `0` byte follows the text and is not counted in `count`, so the
// result can go to C. The string comes from `context.allocator` and the caller frees it; the file stays open, at its end.
// A file that gives its length as zero, or does not give one, as those under `/proc` do, is read until it ends. One that
// never ends, as `/dev/zero`, is read until memory runs out.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-read-rest.bin", base);
// defer file_delete(path);
//
// assert(write_entire_file(path, "abcdef"));
// file, ok := file_open(path);
// assert(ok);
// defer file_close(*file);
//
// assert(file_set_position(file, 2));
// rest, read_ok := read_entire_file(file, zero_terminated = true);
// assert(read_ok && rest == "cdef" && rest.data[rest.count] == 0);
// free(rest);
// ```
// Sources: [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 0:15:22], [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 3:11:57], [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 2:58:51]
read_entire_file :: (f: File, zero_terminated := false) -> string, bool {
    position, ok := file_current_position(f);
    if !ok return "", false;

    length, valid := file_length(f);

    // A length of nothing may only mean the system does not know it, so reading is what tells.
    if position == 0 && (!valid || length == 0) return read_until_end(f, zero_terminated);

    if !valid || length < position return "", false;

    count := length - position;
    allocated := count;

    if zero_terminated {
        if allocated == 0x7fffffffffffffff return "", false;
        allocated += 1;
    }

    memory := cast(*u8) alloc(allocated);
    if !memory && allocated > 0 return "", false;

    result := string.{ count, memory };

    if count > 0 {
        read_ok, total := file_read(f, result.data, count);
        if !read_ok {
            free(result);
            return "", false;
        }

        result.count = total;
    }

    if zero_terminated result.data[result.count] = 0;

    return result, true;
}

#scope_file
read_until_end :: (f: File, zero_terminated: bool) -> string, bool {
    builder: String_Builder;

    defer free_buffers(*builder);

    buffer: [4096] u8;

    while true {
        success, count := file_read(f, buffer.data, buffer.count);

        if !success return "", false;
        if count == 0 break;

        append(*builder, buffer.data, count);
    }

    count := builder_string_length(*builder);
    memory := cast(*u8) alloc(count + (ifx zero_terminated then 1 else 0));

    if !memory && (count > 0 || zero_terminated) return "", false;

    text := builder_to_string(*builder,, temp);

    memcpy(memory, text.data, count);

    if zero_terminated memory[count] = 0;

    return .{ count, memory }, true;
}

#scope_export

// Reads the whole file `name` into a new string. Returns `("", false)` when it cannot be opened or read.
//
// The string comes from `context.allocator` and the caller frees it, also for an empty file, which gives an empty
// string with `true`. The content is bytes: it may hold `0`, line endings are not translated, and it is not checked
// for UTF-8. `zero_terminated` adds an uncounted `0` byte after the text. When the file cannot be opened,
// Nothing is printed for a missing file: the result says so. `log_errors = true` reports it through `context.logger`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-read-entire.txt", base);
// defer file_delete(path);
//
// _, found := read_entire_file(path);
// assert(!found);
//
// assert(write_entire_file(path, "one\r\ntwo\0"));
// text, ok := read_entire_file(path);
// assert(ok && text.count == 9 && text[8] == 0);
// free(text);
// ```
// Sources: [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 0:15:22], [@valigo-2025-02-03-jai-programming-hunting-bugs-my-gaming, 3:11:57], [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 2:58:51]
read_entire_file :: (name: string, zero_terminated := false, log_errors := false) -> string, bool {
    file, ok := file_open(name, log_errors = log_errors);
    if !ok return "", false;
    defer file_close(*file);
    return read_entire_file(file, zero_terminated);
}

// Replaces the file `name` with `data`: it is created if missing and cut to nothing otherwise. Returns `false` when it cannot be
// opened, written or flushed.
//
// On failure the file may be left empty or partly written; the old content is not kept. The name is a path in UTF-8.
// To change a file without ever exposing a partial result, write a second file and `file_move` it into place.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-write-entire.txt", base);
// defer file_delete(path);
//
// assert(write_entire_file(path, "a long first version"));
// assert(write_entire_file(path, "short"));
// text, ok := read_entire_file(path);
// assert(ok && text == "short");
// free(text);
// assert(!write_entire_file(tprint("%/jai-doc-no-such-dir/file", base), "x"));
// ```
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:27], [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:14], [@jblow-stream-2020-12-04-programming-getting-compiler-ready-next, 0:51:39]
write_entire_file :: inline (name: string, data: string) -> bool {
    return write_entire_file(name, data.data, data.count);
}

// Replaces the file `name` with `count` bytes at `data`, as the string form does. A `count` of `0` empties the file;
// `data` may then be `null`. A negative `count`, or `null` data with a positive count, fails without writing.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:27], [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:14], [@jblow-stream-2020-12-04-programming-getting-compiler-ready-next, 0:51:39]
write_entire_file :: (name: string, data: *void, count: int) -> bool {
    file, ok := file_open(name, true);
    if !ok return false;
    defer file_close(*file);
    return file_write(*file, data, count) && file_flush(file);
}

// Replaces the file `name` with the content of `builder`, then resets the builder unless `do_reset` is `false`.
//
// The builder is reset even when the file cannot be opened or written, so the text is gone after a failure.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:27], [@jblow-stream-2022-07-06-bananas-resurrections, 0:31:14], [@jblow-stream-2020-12-04-programming-getting-compiler-ready-next, 0:51:39]
write_entire_file :: (name: string, builder: *String_Builder, do_reset := true) -> bool {
    file, ok := file_open(name, true);
    if !ok {
        if do_reset reset(builder);
        return false;
    }

    defer file_close(*file);

    return file_write(*file, builder, do_reset) && file_flush(file);
}

// Gives a file's whole content as `Map_File_Info.data`; returns `ok` as `false` and empty data when the file cannot be read.
//
// The content is read-only; give the record back with `map_entire_file_end` when done. On Windows it is mapped, so a large file costs
// no copy and the file stays open while the view lives; elsewhere it is read into memory, as `read_entire_file` does.
// `log_errors = true` reports an open failure through `context.logger`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-map-file.txt", base);
// defer file_delete(path);
//
// assert(write_entire_file(path, "mapped text"));
// info, ok := map_entire_file_start(path);
// assert(ok && info.data == "mapped text");
// assert(map_entire_file_end(*info));
// ```
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:51:47]
map_entire_file_start :: (name: string, log_errors := false) -> Map_File_Info, bool {
    #if USE_MAP_FILE {
        mapping, ok := map_file(name, log_errors);
        return .{ data = mapping.data, map_info = mapping }, ok;
    } else {
        data, ok := read_entire_file(name, log_errors = log_errors);
        return .{ data = data }, ok;
    }
}

// Gives back what `map_entire_file_start` returned, and leaves `info` empty: on Windows the view and its file are closed;
// elsewhere the memory the content was read into is freed, with the allocator that was `context.allocator` when it was read.
// Returns `false` if the system refuses to close the view. Releasing an empty record, or one already released, does nothing
// and returns `true`.
//
// ```jai
// Files :: #import "Extensions/File";
// path := tprint("%/jai-doc-map-release.txt", Files.temp_root());
// defer file_delete(path);
//
// assert(write_entire_file(path, "mapped"));
// info, ok := map_entire_file_start(path);
// assert(ok && info.data == "mapped");
// assert(map_entire_file_end(*info));
// assert(info.data.count == 0);
// assert(map_entire_file_end(*info));
// ```
// Sources: [@kujukuju/jaiwasmgl, modules/File.jai:83]
map_entire_file_end :: (info: *Map_File_Info) -> bool {
    #if USE_MAP_FILE {
        released := View.release_view(*info.map_info);
        info.data = "";
        return released;
    } else {
        if info.data.data free(info.data.data);
        info.data = "";
        return true;
    }
}

#scope_module
Seek_Type :: enum {
    START :: 0;
    CURRENT :: 1;
    END :: 2;
}

Strings :: #import "String";
#if OS == .WINDOWS View :: #import "internal/files/windows-view";
Native_Path :: #import "internal/native-path";
