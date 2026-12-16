// Writes the files and directories of `a` under the existing folder `dest_dir`.
//
// Every entry is checked before anything is written: a link or special entry, a name that is
// absolute, climbs out with `..` or holds `\`, `:` or NUL, two entries with the same path, or a file used as a folder fails
// with `.PATH` or `.DUPLICATE`, and sizes past `limits` with `.LIMIT`. Folders are opened without
// following symlinks and files are created new, so an existing file is never overwritten (`.IO`).
// On an error part way through, the files written so far remain; discard the destination. macOS
// and Linux only; elsewhere it fails with `.UNSUPPORTED`.
//
// ```jai,no_run
// #import "File";
//
// items := Archive_Item.[.{ name = "docs/", kind = .DIRECTORY }, .{ name = "docs/a.txt", data = cast([] u8) "hi" }];
// bytes, _ := encode_archive(items, .ZIP);
// defer free(bytes.data);
// archive, _ := read_archive(bytes, .ZIP);
// defer free(*archive);
//
// make_directory_if_it_does_not_exist("unpacked");
// error := extract(*archive, "unpacked");
// assert(error.kind == .NONE);
// ```
extract :: (a: *Archive, dest_dir: string, limits := Archive_Limits.{}) -> Archive_Error {
    if !valid_limits(limits) || a.entries.count > limits.max_entries return problem(.LIMIT, "extraction entry limit");

    names: [..] string;

    defer {
        for names free(it);
        array_free(names);
    }

    seen: Map.Map(string, Archive_Kind);

    defer Map.free(*seen);
    total: s64;

    for a.entries {
        if it.size < 0 || it.size > limits.max_entry || it.size > limits.max_total - total return problem(.LIMIT, "extraction size limit", it.offset, it.name);

        total += it.size;
        if it.size > 0 && (it.compressed_size <= 0 || (it.size - 1) / max(it.compressed_size, 1) >= limits.max_ratio) return problem(.LIMIT, "extraction ratio limit", it.offset, it.name);
        if it.kind != .FILE && it.kind != .DIRECTORY return problem(.PATH, "links and special entries are rejected", it.offset, it.name);

        name, valid := safe_name(it.name);
        if !valid return problem(.PATH, "unsafe extraction path", it.offset, it.name);

        array_add(*names, name);
        _, duplicate := Map.insert(*seen, name, it.kind);
        if duplicate return problem(.DUPLICATE, "duplicate extraction path", it.offset, it.name);
    }

    for names {
        for c, i: it {
            if c != #char "/" continue;
            ancestor := slice(it, 0, i);
            found := Map.find(*seen, ancestor);
            if found && found.* != .DIRECTORY return problem(.PATH, "file used as parent directory", 0, it);
        }
    }

    #if OS == .MACOS || OS == .LINUX {
        root := Posix_Files.open(temp_c_string(dest_dir), Posix_Files.O_RDONLY | Posix_Files.O_DIRECTORY | Posix_Files.O_NOFOLLOW | Posix_Files.O_CLOEXEC);
        if root < 0 return problem(.IO, "cannot open extraction directory");

        defer Posix_Files.close(root);

        for e, i: a.entries {
            path := names[i];
            parent := Posix_Files.dup(root);

            if parent < 0 return problem(.IO, "cannot duplicate directory handle", e.offset, e.name);

            defer Posix_Files.close(parent);
            at: s64;
            while at < path.count {
                end := at;
                while end < path.count && path[end] != #char "/" end += 1;

                component := temp_c_string(slice(path, at, end - at));
                directory := end < path.count || e.kind == .DIRECTORY;

                if directory {
                    // Both opens are relative to a pinned directory; no symlink is followed.
                    Posix_Files.mkdirat(parent, component, 493);
                    child := Posix_Files.openat(parent, component, Posix_Files.O_RDONLY | Posix_Files.O_DIRECTORY | Posix_Files.O_NOFOLLOW | Posix_Files.O_CLOEXEC);
                    if child < 0 return problem(.IO, "cannot open safe parent directory", e.offset, e.name);

                    Posix_Files.close(parent);
                    parent = child;
                } else {
                    fd := Posix_Files.openat(parent, component, Posix_Files.O_WRONLY | Posix_Files.O_CREAT | Posix_Files.O_EXCL | Posix_Files.O_NOFOLLOW | Posix_Files.O_CLOEXEC, cast(u32) 420);
                    if fd < 0 return problem(.IO, "cannot create extraction file", e.offset, e.name);

                    error := copy_entry(a, i, Archive_Writer.{ data = *fd, write_proc = extraction_write });

                    Posix_Files.close(fd);
                    if error.kind != .NONE return error;
                }

                at = end + 1;
            }
        }

        return .{};
    } else return problem(.UNSUPPORTED, "safe extraction requires macOS or Linux");
}

#scope_module
#if OS == .MACOS || OS == .LINUX {
    Posix_Files :: #import "internal/bindings/posix/files";
    Posix_Types :: #import "internal/bindings/posix/types";

    extraction_write :: (data: *void, bytes: [] u8) -> bool {
        fd := cast(*s32) data;
        at: s64;

        while at < bytes.count {
            n := Posix_Files.write(fd.*, bytes.data + at, cast(Posix_Types.size_t) (bytes.count - at));
            if n <= 0 return false;

            at += n;
        }

        return true;
    }
}

safe_name :: (name: string) -> string, bool {
    if !name.count || name[0] == #char "/" return "", false;

    out: String_Builder;

    defer free_buffers(*out);
    at: s64;
    while at < name.count {
        end := at;
        while end < name.count && name[end] != #char "/" {
            c := name[end];
            if c == 0 || c == #char "\\" || c == #char ":" return "", false;
            end += 1;
        }

        part := slice(name, at, end - at);
        if part == ".." return "", false;

        if part.count && part != "." {
            if builder_string_length(*out) append(*out, "/");
            append(*out, part);
        }

        at = end + 1;
    }

    if !builder_string_length(*out) return "", false;

    return builder_to_string(*out), true;
}
