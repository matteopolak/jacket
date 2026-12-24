// Shared libraries: opening one by path, looking up its procedures and variables, and closing it. Linux and macOS use
// `dlopen`, Windows `LoadLibraryW`; there is nothing here for the other targets.

// A library opened by `open_library`. The zero value is a closed library. Close it with `close_library`; do not copy a
// live one.
Shared_Library :: struct {
    handle: *void; // null when closed
    path: string; // as it was opened, owned
}

// Why a library could not be opened or a symbol found.
Library_Error_Kind :: enum u8 {
    NONE;
    NOT_FOUND; // no such file, or a file this program cannot load as a library
    SYMBOL; // the library has no symbol of that name
    CLOSED; // the library is not open
}

// What went wrong. `message` is in temporary storage and is the operating system's own text (`dlerror` on Linux and
// macOS, `FormatMessage` on Windows) when it has one.
Library_Error :: struct {
    kind: Library_Error_Kind;
    message: string;
}

// Opens the shared library at `path`, resolving its symbols at once. Its symbols are private to it: they do not satisfy
// the program's own lookups, and a library has its own globals. A path that is already open gives the open library again,
// so a program that reloads a library writes each build to a new file name. Close the result with `close_library`.
//
// ```jai,skip_on(wasm)
// library, error := open_library("no/such/library.so");
// assert(error.kind == .NOT_FOUND && error.message.count > 0);
// assert(!library.handle);
// ```
open_library :: (path: string) -> Shared_Library, Library_Error {
    library: Shared_Library;

    #if OS == .LINUX || OS == .MACOS || OS == .IOS {
        handle := Posix.dlopen(temp_c_string(path), Posix.RTLD_NOW | Posix.RTLD_LOCAL);

        if !handle return library, .{ .NOT_FOUND, dl_message() };

        library.handle = handle;
    } else #if OS == .WINDOWS {
        handle := Win.LoadLibraryW(temp_wide_string(path));

        if !handle return library, .{ .NOT_FOUND, windows_message(Win.GetLastError()) };

        library.handle = handle;
    }

    library.path = copy_string(path);

    return library, .{};
}

// The address of the procedure or variable `name` in the library, or null with the error. Cast the result to the
// procedure's type; a type that does not match is the caller's to avoid. The address is valid until the library is closed.
//
// ```jai,skip_on(wasm)
// library: Shared_Library; // never opened
// address, error := find_symbol(library, "anything");
// assert(!address && error.kind == .CLOSED);
// ```
find_symbol :: (library: Shared_Library, name: string) -> *void, Library_Error {
    if !library.handle return null, .{ .CLOSED, "the library is not open" };

    address: *void; // stays null where there are no libraries to look in

    #if OS == .LINUX || OS == .MACOS || OS == .IOS {
        address = Posix.dlsym(library.handle, temp_c_string(name));

        if !address return null, .{ .SYMBOL, dl_message() };
    } else #if OS == .WINDOWS {
        address = cast(*void) Win.GetProcAddress(library.handle, temp_c_string(name));

        if !address return null, .{ .SYMBOL, windows_message(Win.GetLastError()) };
    }

    return address, .{};
}

// Unloads the library and releases its path; every address looked up from it is invalid afterwards. The zero value and a
// library already closed are left as they are, so closing twice is safe.
//
// ```jai,skip_on(wasm)
// library: Shared_Library;
// close_library(*library); // nothing to close
// close_library(*library);
// assert(!library.handle);
// ```
close_library :: (library: *Shared_Library) {
    if !library.handle return;

    #if OS == .LINUX || OS == .MACOS || OS == .IOS {
        Posix.dlclose(library.handle);
    } else #if OS == .WINDOWS {
        Win.FreeLibrary(library.handle);
    }

    free(library.path.data);
    library.* = .{};
}

#scope_file

#if OS == .LINUX || OS == .MACOS || OS == .IOS {
    // Only the dynamic loader's bindings: all of POSIX would declare the whole C library in every program that
    // imports System.
    Posix :: #import "internal/bindings/posix/dynamic-loading";

    // The text of the last `dlopen` or `dlsym` failure.
    dl_message :: () -> string {
        message := Posix.dlerror();

        if !message return "unknown error";

        return copy_string(to_string(message),, temp);
    }
} else #if OS == .WINDOWS {
    // Only the kernel declarations: all of `Windows` would parse most of the Windows API in every program that imports System.
    Win :: #import "internal/bindings/windows-api/kernel";

    // The system's text for an error code, without its trailing line break.
    windows_message :: (code: u32) -> string {
        buffer: *u8;

        // FORMAT_MESSAGE_ALLOCATE_BUFFER | FORMAT_MESSAGE_IGNORE_INSERTS | FORMAT_MESSAGE_FROM_SYSTEM
        count := Win.FormatMessageA(0x100 | 0x200 | 0x1000, null, code, 0, cast(*u8) *buffer, 0, null);

        if !count || !buffer return tprint("error %", code);

        while count > 0 && (buffer[count - 1] == #char "\n" || buffer[count - 1] == #char "\r" || buffer[count - 1] == #char " ") count -= 1;

        text := copy_string(string.{ cast(s64) count, buffer },, temp);

        Win.LocalFree(buffer);

        return text;
    }

    temp_wide_string :: (text: string) -> *u16 {
        count := Win.MultiByteToWideChar(65001, 0, text.data, cast(s32) text.count, null, 0);
        wide := cast(*u16) alloc((cast(s64) count + 1) * 2,, temp);

        Win.MultiByteToWideChar(65001, 0, text.data, cast(s32) text.count, wide, count);
        wide[count] = 0;

        return wide;
    }
}

temp_c_string :: (text: string) -> *u8 {
    return to_c_string(text,, temp);
}
