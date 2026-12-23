// Opens the C library streams of `File` and `Extensions/File`. A program started after one is opened does not inherit
// it: an inherited file stays open, and locked, until that program ends too.
#if OS == .WASM {
    Files :: #import "internal/files/wasi-libc";
} else {
    Files :: #import "internal/bindings/posix/files";
}

// The stream for the file at `path`, or null with the reason in `errno`. `mode` is `rb`, `wb`, `wbx`, `ab`, `r+b` or
// `w+b`, as in `fopen`.
open_stream :: (path: *u8, mode: *u8) -> *Files.FILE {
    #if OS != .WASM {
        // The compiler answers `fopen` for code it runs: with an editor's unsaved text, and for a system that is not
        // this machine's.
        if !#compile_time {
            // Not `fopen` with the `e` mode, which macOS ignores.
            flags: s32 = Files.O_CLOEXEC;

            if mode[0] == {
                case #char "w"; flags |= Files.O_CREAT | Files.O_TRUNC;
                case #char "a"; flags |= Files.O_CREAT | Files.O_APPEND;
            }

            if mode[1] == #char "+" flags |= Files.O_RDWR;
            else if mode[0] != #char "r" flags |= Files.O_WRONLY;

            if mode[2] == #char "x" flags |= Files.O_EXCL;

            // Read and write for everyone, less what the process's umask takes away: what `fopen` asks for.
            descriptor := Files.open(path, flags, cast(u32) 0x1B6);

            if descriptor < 0 return null;

            stream := Files.fdopen(descriptor, mode);

            if !stream Files.close(descriptor);

            return stream;
        }
    }

    return Files.fopen(path, mode);
}
