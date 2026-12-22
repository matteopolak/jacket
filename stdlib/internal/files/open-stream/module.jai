// Opens the C library streams of `File` and `Extensions/File`. A program started while one is open does not inherit
// it: an inherited file stays open, and locked, until that program ends too.
#if OS == .WASM {
    Files :: #import "internal/files/wasi-libc";
} else {
    Files :: #import "internal/bindings/posix/files";
}

Access :: enum {
    READ; // an existing file
    REPLACE; // cut to nothing, or created
    APPEND; // written at its end, or created
    CREATE_NEW; // fails when the file exists
    READ_WRITE; // an existing file, kept
    REPLACE_READ_WRITE; // cut to nothing or created, and readable
}

// The stream for the file at `path`, or null with the reason in `errno`.
open_stream :: (path: *u8, access: Access) -> *Files.FILE {
    mode: *u8;

    if #complete access == {
        case .READ; mode = "rb".data;
        case .REPLACE; mode = "wb".data;
        case .APPEND; mode = "ab".data;
        case .CREATE_NEW; mode = "wbx".data;
        case .READ_WRITE; mode = "r+b".data;
        case .REPLACE_READ_WRITE; mode = "w+b".data;
    }

    #if OS == .WASM {
        return Files.fopen(path, mode);
    } else {
        // The compiler answers `fopen` for code it runs: with an editor's unsaved text, and for a system that is not
        // this machine's.
        if #compile_time return Files.fopen(path, mode);

        // Not `fopen` with the `e` mode, which macOS ignores.
        flags: s32;

        if #complete access == {
            case .READ; flags = Files.O_RDONLY;
            case .REPLACE; flags = Files.O_WRONLY | Files.O_CREAT | Files.O_TRUNC;
            case .APPEND; flags = Files.O_WRONLY | Files.O_CREAT | Files.O_APPEND;
            case .CREATE_NEW; flags = Files.O_WRONLY | Files.O_CREAT | Files.O_EXCL;
            case .READ_WRITE; flags = Files.O_RDWR;
            case .REPLACE_READ_WRITE; flags = Files.O_RDWR | Files.O_CREAT | Files.O_TRUNC;
        }

        // Read and write for everyone, less what the process's umask takes away: what `fopen` asks for.
        descriptor := Files.open(path, flags | Files.O_CLOEXEC, cast(u32) 0x1B6);

        if descriptor < 0 return null;

        stream := Files.fdopen(descriptor, ifx access == .CREATE_NEW then "wb".data else mode);

        if !stream Files.close(descriptor);

        return stream;
    }
}
