// Windows file views and final paths: the read-only mapping of a whole file behind `map_entire_file_start`, and the
// final path of an open handle with links followed. Needs only the handle, so `File` and extensions both use it.

// A read-only view of a whole file: `data` is its content, `mapping` the mapping object and `file_handle` the open
// file. Give it back to `release_view`. Writing to `data` faults.
File_View :: struct {
    file_handle: Windows_Api.HANDLE = Windows_Api.INVALID_HANDLE_VALUE;
    mapping: Windows_Api.HANDLE = null;
    data: string;
}

#assert size_of(File_View) == 32;

// Unmaps the view, closes the mapping and the file. Safe to call again on the same view; returns `false` if the system
// refuses.
release_view :: (view: *File_View) -> bool {
    if view.data.data {
        if Windows_Api.UnmapViewOfFile(view.data.data) == 0 return false;
        view.data = "";
    }

    if view.mapping {
        if Windows_Api.CloseHandle(view.mapping) == 0 return false;
        view.mapping = null;
    }

    if view.file_handle != null && view.file_handle != Windows_Api.INVALID_HANDLE_VALUE {
        if Windows_Api.CloseHandle(view.file_handle) == 0 return false;
        view.file_handle = Windows_Api.INVALID_HANDLE_VALUE;
    }

    return true;
}

// The final path of an open file, with links followed, in a new string that the caller frees; `""` when `handle` is
// not open or the system cannot say. Windows spells it with the `\\?\` prefix and `\` separators.
final_path_of_handle :: (handle: Windows_Api.HANDLE) -> string {
    if handle == null || handle == Windows_Api.INVALID_HANDLE_VALUE return "";

    capacity := Windows_Api.GetFinalPathNameByHandleW(handle, null, 0, 0);
    while capacity > 0 {
        buffer := cast(*u16) alloc(cast(s64) capacity * 2);

        defer free(buffer);
        count := Windows_Api.GetFinalPathNameByHandleW(handle, buffer, capacity, 0);
        if count == 0 return "";

        if count < capacity {
            result, ok := Text.utf8_text(buffer, count);
            if !ok return "";
            return result;
        }

        capacity = count;
    }

    return "";
}

// The final path of the file or directory `path`, with links followed, in a new string that the caller frees; `""` when
// it does not exist.
final_path_of :: (path: string) -> string {
    wide := Text.utf16_path(path);

    defer free(wide);
    if !wide return "";

    handle := Windows_Api.CreateFileW(wide, 0, Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE,
                                null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null);
    if handle == Windows_Api.INVALID_HANDLE_VALUE return "";

    defer Windows_Api.CloseHandle(handle);

    return final_path_of_handle(handle);
}

#scope_file
#import "Basic";
Windows_Api :: #import "internal/bindings/windows-api/kernel";
Text :: #import "internal/files/windows-text";
