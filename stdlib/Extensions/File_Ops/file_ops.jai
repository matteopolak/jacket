#import "Basic";
F :: #import "File";

#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api";
    Text :: #import "internal/files/windows-text";
    Utilities :: #import "File_Utilities";
} else {
    #if OS == .WASM Posix :: #import "internal/files/wasi-libc";
    else Posix :: #import "internal/bindings/posix/files";
}

// Sets the length of `file` to `length` bytes and returns whether it worked. A shorter length drops the tail; a longer
// one adds bytes that read as zeros. The file must be open for writing.
//
// Bytes written but not yet flushed are written first, so they count: truncating to a length below them drops them, and
// above them keeps them. The write position does not move, so a write after cutting a file below the position makes a gap
// of zeros. Failure is reported by the result: a closed file, a negative length, a file opened only for reading, or a
// system error.
//
// On Windows the new bytes of a longer file are whatever the file system gives; NTFS gives zeros.
//
// ```jai
// #import "File";
// #import "Extensions/Environment";
// #import "Extensions/File_Ops";
// path := tprint("%/jai-doc-truncate.bin", temp_directory());
// defer file_delete(path);
//
// file, ok := file_open(path, for_writing = true);
// assert(ok && file_write(*file, "hello world"));
// assert(file_truncate(file, 5));
// file_close(*file);
//
// text, read_ok := read_entire_file(path);
// assert(read_ok && text == "hello");
// free(text);
// ```
file_truncate :: (file: F.File, length: s64) -> bool {
    if !F.is_valid(file) || length < 0 return false;

    #if OS == .WINDOWS {
        position, found := F.file_current_position(file);

        if !found || !F.file_set_position(file, length) return false;

        cut := Windows_Api.SetEndOfFile(file.handle) != 0;
        restored := F.file_set_position(file, position);

        return cut && restored;
    } else {
        if !F.file_flush(file) return false;

        descriptor := Posix.fileno(file.handle);

        return descriptor >= 0 && Posix.ftruncate(descriptor, length) == 0;
    }
}

// Asks the system to write everything of `file` to the device and returns whether that worked: `fsync` on Unix targets
// and `FlushFileBuffers` on Windows. Bytes still held in the file's own buffer are written first.
//
// When it returns `true` the bytes written so far survive a power cut. That is what `file_flush` does not promise: it only
// lets other readers see the bytes. A newly created file also needs its folder synced to be sure the name survives; see
// `sync_directory`. Some devices lie about having written; nothing here can see that. On macOS `fsync` itself does not wait
// for the drive to empty its cache.
//
// ```jai
// #import "File";
// #import "Extensions/Environment";
// #import "Extensions/File_Ops";
// path := tprint("%/jai-doc-sync.bin", temp_directory());
// defer file_delete(path);
//
// file, ok := file_open(path, for_writing = true);
// assert(ok && file_write(*file, "committed"));
// assert(file_sync(file));
// file_close(*file);
// ```
file_sync :: (file: F.File) -> bool {
    if !F.is_valid(file) return false;

    #if OS == .WINDOWS {
        return Windows_Api.FlushFileBuffers(file.handle) != 0;
    } else {
        if !F.file_flush(file) return false;

        descriptor := Posix.fileno(file.handle);

        return descriptor >= 0 && Posix.fsync(descriptor) == 0;
    }
}

// Makes the directory `path` itself durable, so that a name just created, renamed or removed in it survives a power cut.
// Returns whether it worked. Call it after `replace_file` or after creating a file you must not lose.
//
// On Windows the work is done by `replace_file`, which writes through, and a folder cannot be opened like a file: this
// returns `true` for an existing folder without doing anything more.
//
// ```jai
// #import "Extensions/Environment";
// #import "Extensions/File_Ops";
// assert(sync_directory(temp_directory()));
// assert(!sync_directory(tprint("%/jai-doc-no-such-folder", temp_directory())));
// ```
sync_directory :: (path: string) -> bool {
    #if OS == .WINDOWS {
        directory, found := Utilities.is_directory(path);

        return directory && found;
    } else {
        folder, opened := F.file_open(path);

        if !opened return false;

        defer F.file_close(*folder);

        return file_sync(folder);
    }
}

// Moves the file `from` to `to`, replacing `to` when it exists, and returns whether it worked. A reader of `to` sees the
// old content or the new, never a mixture, even if the program or the machine stops half way: it is one step of the file
// system (`rename` on Unix targets, `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` on Windows).
//
// Both paths must be on the same volume. A missing `from` fails and leaves `to` alone, and so does a `to` that is a
// folder. To change a file safely, write the new content to a second file in the same folder, `file_sync` it, then
// replace; call `sync_directory` on the folder afterwards when the rename itself must survive a power cut. On Windows
// the move is written through before it returns.
//
// ```jai
// #import "File";
// #import "Extensions/Environment";
// #import "Extensions/File_Ops";
// path := tprint("%/jai-doc-replace.txt", temp_directory());
// beside := tprint("%.new", path);
// defer file_delete(path);
//
// assert(write_entire_file(path, "old"));
// assert(write_entire_file(beside, "new"));
// assert(replace_file(beside, path));
//
// text, ok := read_entire_file(path);
// assert(ok && text == "new");
// free(text);
// ```
replace_file :: (from: string, to: string) -> bool {
    #if OS == .WINDOWS {
        wide_from := Text.to_utf16(from);

        if !wide_from return false;

        defer free(wide_from);
        wide_to := Text.to_utf16(to);

        if !wide_to return false;

        defer free(wide_to);

        return Windows_Api.MoveFileExW(wide_from, wide_to, Windows_Api.MOVEFILE_REPLACE_EXISTING | Windows_Api.MOVEFILE_WRITE_THROUGH) != 0;
    } else {
        return F.file_move(from, to);
    }
}
