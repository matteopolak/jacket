// What a program saves for its user: settings and save games, as bytes under names.
//
// The program says its own name, so that two programs never share saves and renaming the
// executable loses nothing:
//
// ```jai,skip_on(wasm)
// Storage :: #import "Extensions/Storage"(NAME = "docs-storage");
//
// error := Storage.save("settings.txt", cast([] u8) "volume=7");
// assert(error == .NONE);
//
// bytes, load_error := Storage.load("settings.txt");
// defer array_free(bytes);
// assert(load_error == .NONE && cast(string) bytes == "volume=7");
//
// Storage.delete("settings.txt");
// ```
//
// A name is relative and uses `/`, such as `saves/slot-1.json`. Every platform refuses the same
// names with `.BAD_NAME` (see [is_storage_name]), so a program that works on one works on all.
// Names that differ only in letter case are one save on Windows and macOS and two elsewhere.
//
// Where the bytes go:
//
// - Linux, macOS and Windows: a folder named NAME in the user's settings folder (`config_directory`
//   of `Extensions/File`). A save replaces the file atomically.
// - Android (a program built on `Extensions/Android_App`) and iOS: the app's own private files.
// - WASI: the file system, when the command is given `HOME` or `XDG_CONFIG_HOME`.
// - A web page: IndexedDB, when the page sets up storage (see `docs/extensions/storage.md`).
//
// Where there is no such place, every call returns `.UNAVAILABLE`; nothing is kept in memory
// instead. Json is the job of `Extensions/Json`.

#module_parameters(
    // The program's name, which is the folder its saves go in: letters, digits, '-', '_' and
    // '.', starting with a letter or digit, at most 64 bytes. Required.
    NAME := ""
);

#assert NAME != "", "Extensions/Storage needs the program's name: Storage :: #import \"Extensions/Storage\"(NAME = \"my-game\");";
#assert is_program_name(NAME), "Extensions/Storage: NAME must be a folder name: letters, digits, '-', '_' and '.', starting with a letter or digit, at most 64 bytes, not ending in '.' and not a Windows device name.";

// Why a call failed. `NONE` means it did not.
//
// ```jai,skip_on(wasm)
// Storage :: #import "Extensions/Storage"(NAME = "docs-storage");
//
// _, error := Storage.load("never-saved");
// assert(error == .NOT_FOUND);
// assert(Storage.save("../up", .[]) == .BAD_NAME);
// ```
Storage_Error :: enum u8 {
    NONE;
    // Nothing is saved under the name.
    NOT_FOUND;
    // The name is not a storage name, or one save would have to be a folder of another.
    BAD_NAME;
    // No room: the disk, the browser's quota or the page's limits are full.
    FULL;
    // There is nowhere to save here: no settings folder, or a page that offers no storage.
    UNAVAILABLE;
    // The system refused or failed.
    FAILED;
}

// Saves `data` under `name`, replacing what was there. A reader never sees half of it.
//
// ```jai,skip_on(wasm)
// Storage :: #import "Extensions/Storage"(NAME = "docs-storage");
//
// assert(Storage.save("saves/slot-1", cast([] u8) "level 3") == .NONE);
// assert(Storage.save("saves/slot-1", cast([] u8) "level 4") == .NONE);
//
// bytes, error := Storage.load("saves/slot-1");
// defer array_free(bytes);
// assert(cast(string) bytes == "level 4");
//
// Storage.delete("saves/slot-1");
// ```
save :: (name: string, data: [] u8) -> Storage_Error #must {
    if !is_storage_name(name) return .BAD_NAME;

    #if OS == .WASM {
        if on_a_page() return page_save(name, data);
    }

    return folder_save(name, data);
}

// The bytes saved under `name`. They use `context.allocator`; free them with `array_free`. The
// bytes are empty unless the error is `.NONE`.
//
// ```jai,skip_on(wasm)
// Storage :: #import "Extensions/Storage"(NAME = "docs-storage");
//
// bytes, error := Storage.load("never-saved");
// assert(error == .NOT_FOUND && bytes.count == 0);
// ```
load :: (name: string) -> bytes: [] u8, error: Storage_Error {
    if !is_storage_name(name) return .[], .BAD_NAME;

    #if OS == .WASM {
        if on_a_page() {
            bytes, error := page_load(name);
            return bytes, error;
        }
    }

    bytes, error := folder_load(name);

    return bytes, error;
}

// Deletes what is saved under `name`.
//
// ```jai,skip_on(wasm)
// Storage :: #import "Extensions/Storage"(NAME = "docs-storage");
//
// assert(Storage.save("draft", cast([] u8) "x") == .NONE);
// assert(Storage.delete("draft") == .NONE);
// assert(Storage.delete("draft") == .NOT_FOUND);
// ```
delete :: (name: string) -> Storage_Error {
    if !is_storage_name(name) return .BAD_NAME;

    #if OS == .WASM {
        if on_a_page() return page_delete(name);
    }

    return folder_delete(name);
}

// Every saved name, sorted by its bytes. Free the result with [free_names].
//
// ```jai,skip_on(wasm)
// Storage :: #import "Extensions/Storage"(NAME = "docs-storage-list");
//
// assert(Storage.save("b", cast([] u8) "2") == .NONE);
// assert(Storage.save("a/one", cast([] u8) "1") == .NONE);
//
// names, error := Storage.list();
// defer Storage.free_names(names);
// assert(error == .NONE && names.count == 2);
// assert(names[0] == "a/one" && names[1] == "b");
//
// Storage.delete("a/one");
// Storage.delete("b");
// ```
list :: () -> names: [] string, error: Storage_Error {
    #if OS == .WASM {
        if on_a_page() {
            names, error := page_list();
            return names, error;
        }
    }

    names, error := folder_list();

    return names, error;
}

// Frees what [list] returned: each name and the array.
//
// ```jai
// Storage :: #import "Extensions/Storage"(NAME = "docs-storage");
//
// names, error := Storage.list();
// Storage.free_names(names);
// ```
free_names :: (names: [] string) {
    for names free(it);
    array_free(names);
}

// Whether `name` can be saved under, the same on every platform. It is a relative path with `/`
// that stays inside the program's folder, as for `asset_path_is_relative` of `Extensions/Assets`,
// and also: valid UTF-8 of at most 1024 bytes; components of at most 200 bytes, none `.`, none
// ending in '.' or a space, none a Windows device name (`con`, `nul`, `com1`, ...); none of
// `< > " | ? *` or a control character; and no component ending like the temporary file of an
// atomic write (`.part` and twelve letters or digits).
//
// ```jai
// Storage :: #import "Extensions/Storage"(NAME = "docs-storage");
//
// assert(Storage.is_storage_name("saves/slot 1.json"));
// assert(!Storage.is_storage_name("../escape"));
// assert(!Storage.is_storage_name("con.txt"));
// assert(!Storage.is_storage_name("a?b"));
// ```
is_storage_name :: (name: string) -> bool {
    if name.count > 1024 || !Paths.stays_inside(name) || !Utf8.is_valid(name) return false;

    start := 0;

    for i: 0..name.count {
        if i < name.count {
            c := name[i];

            if c < 32 || c == 127 || c == #char "<" || c == #char ">" || c == #char "\"" return false;
            if c == #char "|" || c == #char "?" || c == #char "*" return false;
            if c != #char "/" continue;
        }

        if !portable_component(.{ i - start, name.data + start }) return false;

        start = i + 1;
    }

    return true;
}

#scope_module

// Whether `part` is the name `Extensions/File` writes beside a file before renaming it over: it
// ends in `.part` and twelve letters or digits.
is_temporary_name :: (part: string) -> bool {
    if part.count < 17 return false;

    tail := string.{ 17, part.data + part.count - 17 };

    if !starts_with(tail, ".part") return false;

    for 5..16 {
        c := tail[it];

        if !(c >= #char "a" && c <= #char "z" || c >= #char "0" && c <= #char "9") return false;
    }

    return true;
}

#scope_file

portable_component :: (part: string) -> bool {
    if part.count > 200 || part == "." return false;

    last := part[part.count - 1];

    if last == #char "." || last == #char " " return false;
    if is_device_name(part) return false;

    return !is_temporary_name(part);
}

// `con`, `prn`, `aux`, `nul`, `com0`-`com9` and `lpt0`-`lpt9`, with or without an extension.
is_device_name :: (part: string) -> bool {
    count := 0;

    while count < part.count && part[count] != #char "." count += 1;

    stem := string.{ count, part.data };

    if stem.count == 3 {
        for string.["con", "prn", "aux", "nul"] if equal_nocase(stem, it) return true;
    }

    if stem.count == 4 && stem[3] >= #char "0" && stem[3] <= #char "9" {
        prefix := string.{ 3, stem.data };

        return equal_nocase(prefix, "com") || equal_nocase(prefix, "lpt");
    }

    return false;
}

#scope_module

is_program_name :: (name: string) -> bool {
    if !name || name.count > 64 || name[name.count - 1] == #char "." return false;

    for c: name {
        if c >= #char "a" && c <= #char "z" || c >= #char "A" && c <= #char "Z" || c >= #char "0" && c <= #char "9" continue;
        if it_index == 0 || !(c == #char "-" || c == #char "_" || c == #char ".") return false;
    }

    return !is_device_name(name);
}

#import "Basic";
#import "String";
Paths :: #import "internal/relative-path";
Utf8 :: #import "Extensions/Text";

#load "folder.jai";

#if OS == .WASM {
    #load "page.jai";
}
