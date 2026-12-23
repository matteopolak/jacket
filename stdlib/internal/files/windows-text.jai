to_utf16 :: (text: string) -> *u16 {
    if text.count > 0x7fffffff return null;
    if !Native_Path.is_valid(text) return null;

    if text.count == 0 {
        result := cast(*u16) alloc(2);
        if result result.* = 0;
        return result;
    }

    count := Windows_Api.MultiByteToWideChar(65001, 8, text.data, cast(s32) text.count, null, 0);
    if count <= 0 return null;

    result := cast(*u16) alloc((cast(s64) count + 1) * 2);
    if !result return null;

    if Windows_Api.MultiByteToWideChar(65001, 8, text.data, cast(s32) text.count, result, count) != count {
        free(result);
        return null;
    }

    result[count] = 0;

    return result;
}

// As to_utf16, for the path of a file or folder, which is never empty. Every Windows call that takes a path gets it from
// here: without the `\\?\` prefix Windows stops at 260 characters (248 for a new folder), so a path whose full form is that
// long is made absolute and normalized and given the prefix (`\\?\UNC\` for a share). A shorter one is passed as written.
utf16_path :: (text: string) -> *u16 {
    if text.count == 0 return null;

    path := to_utf16(text);

    if !path return null;

    long := extended(path);

    if !long return path;

    free(path);

    return long;
}

// Windows starts no program in a folder whose full path is longer than 258 characters, with or without `\\?\`. Call this
// when `CreateProcessW` refused `folder` (ERROR_DIRECTORY): it logs an error if the folder is there and its length is why,
// and says whether it did. `program` names what was to be started, when the caller knows it.
log_refused_working_folder :: (folder: string, program := "") -> bool {
    path := utf16_path(folder);
    written := to_utf16(folder);

    defer free(path);
    defer free(written);
    if !path || !written return false;

    attributes := Windows_Api.GetFileAttributesW(path);

    if attributes == 0xffff_ffff || !(attributes & 0x10) return false; // FILE_ATTRIBUTE_DIRECTORY

    // The size asked for counts the terminating NUL.
    length := cast(s64) Windows_Api.GetFullPathNameW(written, 0, null, null) - 1;

    if length <= 258 return false;

    if program log_error("cannot run %: Windows starts no program in a working folder whose full path is longer than 258 characters. This one has %: %", program, length, folder);
    else log_error("Windows starts no program in a working folder whose full path is longer than 258 characters. This one has %: %", length, folder);

    return true;
}

// Converts count units; -1 reads up to the terminating NUL, which the result does not include.
from_utf16 :: (text: *u16, count: s32 = -1) -> string, bool {
    bytes := Windows_Api.WideCharToMultiByte(65001, 0x80, text, count, null, 0, null, null);
    if bytes <= 0 return "", false;

    result := alloc_string(bytes);
    if Windows_Api.WideCharToMultiByte(65001, 0x80, text, count, result.data, bytes, null, null) != bytes {
        free(result);
        return "", false;
    }

    if count == -1 result.count -= 1;

    return result, true;
}

// Converts exactly count units of a buffer the OS filled; an empty buffer is valid.
utf8_text :: (text: *u16, count: s64) -> string, bool {
    if count < 0 || count > 0x7fffffff || (!text && count > 0) return "", false;
    if count == 0 return "", true;

    return from_utf16(text, cast(s32) count);
}

#scope_file

LONG_PATH :: 248;

// The `\\?\` form of `path` when its full form needs one, or null.
extended :: (path: *u16) -> *u16 {
    length := 0;

    while path[length] length += 1;

    separator :: (unit: u16) -> bool {
        return unit == #char "\\" || unit == #char "/";
    }

    // Windows counts a rooted path as written, before `.` and `..` are taken out of it, and a relative one once it is full.
    rooted := length >= 3 && ((path[1] == #char ":" && separator(path[2])) || (separator(path[0]) && separator(path[1])));

    if rooted && length < LONG_PATH return null;

    needed := Windows_Api.GetFullPathNameW(path, 0, null, null);

    if needed == 0 return null;

    full := cast(*u16) alloc(cast(s64) needed * 2);

    if !full return null;

    defer free(full);

    count := cast(s64) Windows_Api.GetFullPathNameW(path, needed, full, null);

    if count == 0 || count >= needed return null;
    if length < LONG_PATH && count < LONG_PATH return null;

    share := separator(full[0]) && separator(full[1]);

    // A device (`\\.\`) or a path that has the prefix already.
    if share && (full[2] == #char "." || full[2] == #char "?") return null;

    prefix := ifx share then "\\\\?\\UNC\\" else "\\\\?\\";
    skipped := ifx share then 2 else 0; // the share's own `\\`
    result := cast(*u16) alloc((prefix.count + count - skipped + 1) * 2);

    if !result return null;

    for 0..prefix.count - 1 result[it] = prefix[it];

    memcpy(result + prefix.count, full + skipped, (count - skipped + 1) * 2);

    return result;
}

#import "Basic";
Windows_Api :: #import "internal/bindings/windows-api/kernel";
Native_Path :: #import "internal/native-path";
