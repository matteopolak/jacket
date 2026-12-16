// Memory mapping: a file's bytes as memory, without reading them first.

// Maps the whole file `path` into memory. Read-only unless `writable`, which maps the file for reading and writing and
// shares changes with the file. The file's bytes are `mapping.data`; an empty file gives an empty mapping. Do not shrink
// the file while it is mapped. Release it with `unmap`.
//
// Not available on wasm: the call fails with `UNSUPPORTED`.
//
// ```jai,skip_on(wasm)
// folder := make_temp_dir("jai-doc-map-");
// defer remove_temp_dir(*folder);
// path := join(folder.path, "m.txt");
//
// assert(!failed(write_text(path, "mapped")));
// mapping, failure := map(path);
// assert(!failed(failure) && mapping.data.count == 6 && mapping.data[0] == #char "m");
// assert(!failed(unmap(*mapping)));
// assert(mapping.data.count == 0);
// ```
map :: (path: string, writable := false) -> Mapping, Fs_Failure {
    stream, failure := open(path, ifx writable then Open_Mode.READ_WRITE else Open_Mode.READ);

    if failed(failure) return .{}, failure;

    defer close(*stream);

    length, size_failure := size(*stream);

    if failed(size_failure) {
        size_failure.path = path;
        return .{}, size_failure;
    }

    if length == 0 return .{}, .{};

    mapping, map_failure := sys_map(*stream, length, writable);

    if failed(map_failure) map_failure.path = path;

    return mapping, map_failure;
}

// Writes a writable mapping's changes back to the file and waits until the system has them.
flush_mapping :: (mapping: *Mapping) -> Fs_Failure {
    if !mapping.base || !mapping.writable return .{};

    return sys_map_flush(mapping);
}

// Releases a mapping and leaves `data` empty. Releasing an empty or released mapping does nothing. The old `data` must
// not be used afterwards.
unmap :: (mapping: *Mapping) -> Fs_Failure {
    if !mapping.base {
        mapping.* = .{};
        return .{};
    }

    failure := sys_unmap(mapping);

    if !failed(failure) mapping.* = .{};

    return failure;
}
