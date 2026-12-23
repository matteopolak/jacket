// Saves in a web page: the page's host functions keep them in IndexedDB.

#scope_module

// Whether a web page runs the program. A page answers that it provides `jai_host_provides`
// itself; a WASI command answers that it provides nothing and uses its file system.
on_a_page :: () -> bool {
    return provides("jai_host_provides");
}

page_save :: (name: string, data: [] u8) -> Storage_Error {
    if !provides("jai_storage_save") return .UNAVAILABLE;

    return to_error(jai_storage_save(NAME.data, cast(u64) NAME.count, name.data, cast(u64) name.count, data.data, cast(u64) data.count));
}

page_load :: (name: string) -> [] u8, Storage_Error {
    if !provides("jai_storage_load") return .[], .UNAVAILABLE;

    bytes, error := take(jai_storage_load(NAME.data, cast(u64) NAME.count, name.data, cast(u64) name.count));

    return bytes, error;
}

page_delete :: (name: string) -> Storage_Error {
    if !provides("jai_storage_delete") return .UNAVAILABLE;

    return to_error(jai_storage_delete(NAME.data, cast(u64) NAME.count, name.data, cast(u64) name.count));
}

page_list :: () -> [] string, Storage_Error {
    if !provides("jai_storage_list") return .[], .UNAVAILABLE;

    bytes, error := take(jai_storage_list(NAME.data, cast(u64) NAME.count));

    if error != .NONE return .[], error;

    defer array_free(bytes);

    // Each name ends in a NUL, which no name holds.
    names: [..] string;
    start := 0;

    for bytes {
        if it != 0 continue;

        array_add(*names, copy_string(.{ it_index - start, bytes.data + start }));
        start = it_index + 1;
    }

    return names, .NONE;
}

#scope_file

provides :: (procedure: string) -> bool {
    return jai_host_provides(procedure.data, cast(u64) procedure.count) != 0;
}

to_error :: (status: s32) -> Storage_Error {
    if status < 0 || status > cast(s32) Storage_Error.FAILED return .FAILED;

    return cast(Storage_Error) status;
}

// The bytes the page holds under `handle`, or the error that a handle of 0 or less stands for.
take :: (handle: s64) -> [] u8, Storage_Error {
    if handle <= 0 return .[], to_error(cast(s32) -handle);

    size := jai_storage_size(handle);
    bytes := NewArray(size, u8, initialize = false);

    if jai_storage_take(handle, bytes.data, cast(u64) bytes.count) == 0 {
        array_free(bytes);
        return .[], .FAILED;
    }

    return bytes, .NONE;
}

#import "Basic";
Wasm_Host :: #import "internal/bindings/wasm-host";

jai_host_provides :: Wasm_Host.jai_host_provides;
jai_storage_save :: Wasm_Host.jai_storage_save;
jai_storage_load :: Wasm_Host.jai_storage_load;
jai_storage_delete :: Wasm_Host.jai_storage_delete;
jai_storage_list :: Wasm_Host.jai_storage_list;
jai_storage_size :: Wasm_Host.jai_storage_size;
jai_storage_take :: Wasm_Host.jai_storage_take;
