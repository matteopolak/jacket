# File_Ops

`#import "Extensions/File_Ops"` adds what a program needs to survive a crash or a power cut and that `File` leaves out.

```jai
#import "File";
#import "Extensions/Environment";
#import "Extensions/File_Ops";

path := tprint("%/state.txt", temp_directory());
beside := tprint("%.new", path);

file, ok := file_open(beside, for_writing = true);
if ok {
    file_write(*file, "new content");
    file_sync(file);          // on the device before the name changes
    file_close(*file);
    replace_file(beside, path);
    sync_directory(temp_directory());
}
```

| Procedure | Does |
| --- | --- |
| `file_truncate(file, length)` | Sets the length of an open file. Shorter drops the tail, longer adds zeros. The write position stays where it was. |
| `file_sync(file)` | Writes the file's bytes to the device: `fsync` on Unix targets, `FlushFileBuffers` on Windows. |
| `sync_directory(path)` | Makes a folder's entries durable, so a created or renamed name survives a power cut. |
| `replace_file(from, to)` | Moves `from` over `to` in one step: `rename` on Unix targets, `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` on Windows. |

## What each one promises

- `file_flush` only lets other readers see the bytes. `file_sync` is the call that asks the device to keep them. Bytes still in the file's own buffer are written first.
- On macOS `fsync` does not wait for the drive to empty its cache, so a power cut can still lose the bytes there.
- `replace_file` leaves a reader the old content or the new, never a mixture. Both paths must be on one volume. A missing source fails and leaves the target alone; a target that is a folder is not replaced.
- A file that must not be lost goes through all three: write a new file, `file_sync` it, `replace_file` it, then `sync_directory` its folder. On Windows the move is written through before `replace_file` returns, and `sync_directory` only checks that the folder exists.
- Every procedure reports failure by its result and does not stop the program: a closed file, a negative length, or a file opened only for reading make `file_truncate` return `false`.

## Where they run

Linux, macOS, Windows, WebAssembly (WASI: `fd_sync` and `fd_filestat_set_size`) and the interpreter's sandboxed files. The Windows code is checked by the compiler for the Windows target, and the interpreter's Windows stand-ins have unit tests; it has not been run on a Windows machine.
