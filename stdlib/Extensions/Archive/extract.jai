// Writes the files, folders and links of `a` under the existing folder `dest_dir`.
//
// Every entry is checked before anything is written. A name that is absolute, climbs out with `..` or holds `\`, `:` or NUL,
// two entries with the same path, a file or link used as a folder, and a device or other special record fail with `.PATH` or
// `.DUPLICATE`, and sizes past `limits` with `.LIMIT`. A symbolic link must be relative and, read from the folder it is in,
// stay inside `dest_dir` (`..` may not go above it, and may follow a name only when the archive makes that folder, so no
// link can lead another one out); no entry may be placed below a link, so no later entry is written through
// one. A hard link must name a file entry that comes earlier. Anything else fails with `.PATH` and nothing is written.
//
// A path under `dest_dir` longer than 65535 bytes or of more than 2048 names, or a symbolic link's target longer than
// 65535 bytes, fails with `.LIMIT`; the message says which. `limits` does not change these.
//
// A folder entry that names `dest_dir` itself (`./`, as `tar -C folder .` writes) is skipped.
//
// `strip_components` drops that many leading folders from every name and hard link target, as `tar --strip-components`
// does; a symbolic link's target is created as written. An entry with no name left is skipped. Files get the permission bits
// of their entry (no more than `0o777`: never a set-user-id bit), or `0o644` when it has none.
//
// Folders are opened without following symlinks and files are created new, so an existing file is never overwritten (`.IO`),
// and a link already in `dest_dir` is never followed. On Windows the checks are made with the standard calls, one step before
// the write, so the destination must not be changed by another program during the call; creating a link there needs the right
// to make one (developer mode or an administrator). On an error part way through, what was written so far remains; discard the
// destination. Not on wasm: it fails with `.UNSUPPORTED`.
//
// ```jai,no_run
// #import "File";
//
// items := Archive_Item.[.{ name = "docs/", kind = .DIRECTORY }, .{ name = "docs/a.txt", data = cast([] u8) "hi" }, .{ name = "docs/latest", kind = .SYMLINK, link = "a.txt" }];
// bytes, _ := encode_archive(items, .TAR);
// defer free(bytes.data);
// archive, _ := read_archive(bytes, .TAR);
// defer free(*archive);
//
// make_directory_if_it_does_not_exist("unpacked");
// error := extract(*archive, "unpacked");
// assert(error.kind == .NONE);
// ```
extract :: (a: *Archive, dest_dir: string, limits := Archive_Limits.{}, strip_components := 0) -> Archive_Error {
    if !valid_limits(limits) || a.entries.count > limits.max_entries return problem(.LIMIT, "extraction entry limit");
    if strip_components < 0 return problem(.PATH, "negative strip_components");

    names: [..] string; // the place of each entry under `dest_dir`; empty when the entry is skipped
    links: [..] string; // a symlink's target as written, a hard link's target as a place under `dest_dir`

    defer {
        for names free(it);
        for links free(it);
        array_free(names);
        array_free(links);
    }

    tree: Path_Tree;
    places: [..] s64; // each entry's node in `tree`; -1 when the entry is skipped

    array_add(*tree.nodes, .{});

    defer {
        Map.free(*tree.children);
        array_free(tree.nodes);
        array_free(places);
    }

    total: s64;

    for a.entries {
        if it.size < 0 || it.size > limits.max_entry || it.size > limits.max_total - total return problem(.LIMIT, "extraction size limit", it.offset, it.name);

        total += it.size;
        if it.size > 0 && (it.compressed_size <= 0 || (it.size - 1) / max(it.compressed_size, 1) >= limits.max_ratio) return problem(.LIMIT, "extraction ratio limit", it.offset, it.name);
        if it.kind == .OTHER return problem(.PATH, "special entries are rejected", it.offset, it.name);

        name, valid := safe_name(it.name);
        // Only a folder may stand for `dest_dir` itself (`./`); it needs nothing done.
        if !valid || (!name.count && it.kind != .DIRECTORY) return problem(.PATH, "unsafe extraction path", it.offset, it.name);

        full := name;

        name = strip_leading(name, strip_components);

        if full.count free(full);

        if !name.count {
            array_add(*names, "");
            array_add(*links, "");
            array_add(*places, -1);
            continue;
        }

        link := "";
        adopted := false;

        defer if !adopted {
            if name.count free(name);
            if link.count free(link);
        }

        if name.count > MAX_PATH_BYTES return problem(.LIMIT, "extraction path longer than 65535 bytes", it.offset, it.name);

        depth := 1;

        for c: name if c == #char "/" depth += 1;
        if depth > MAX_PATH_DEPTH return problem(.LIMIT, "extraction path deeper than 2048 names", it.offset, it.name);

        if it.kind == .SYMLINK {
            if it.link.count > MAX_PATH_BYTES return problem(.LIMIT, "link target longer than 65535 bytes", it.offset, it.name);

            link = copy_string(it.link);
        } else if it.kind == .HARDLINK {
            target, target_valid := safe_name(it.link);
            if !target_valid return problem(.PATH, "unsafe hard link target", it.offset, it.name);

            stripped := strip_leading(target, strip_components);

            free(target);

            earlier := find_entry_at(*tree, stripped);

            if earlier < 0 || a.entries[earlier].kind != .FILE {
                free(stripped);
                return problem(.PATH, "a hard link must name a file that comes earlier", it.offset, it.name);
            }

            link = stripped;
        }

        array_add(*names, name);
        array_add(*links, link);
        adopted = true;
        place := add_path(*tree, name);

        array_add(*places, place);
        if tree.nodes[place].entry >= 0 return problem(.DUPLICATE, "duplicate extraction path", it.offset, it.name);

        tree.nodes[place].entry = it_index;
    }

    for places {
        if it < 0 continue;

        // Node 0 is `dest_dir`, above every name.
        above := tree.nodes[it].parent;

        while above {
            entry := tree.nodes[above].entry;
            if entry >= 0 && a.entries[entry].kind != .DIRECTORY return problem(.PATH, "file or link used as parent directory", 0, names[it_index]);

            above = tree.nodes[above].parent;
        }
    }

    for a.entries {
        if it.kind != .SYMLINK || places[it_index] < 0 continue;
        if !link_stays_inside(*tree, a.entries, places[it_index], links[it_index]) return problem(.PATH, "a link leaves the extraction folder", it.offset, it.name);
    }

    #if OS == .MACOS || OS == .IOS || OS == .LINUX {
        root := Posix_Files.open(temp_c_string(dest_dir), Posix_Files.O_RDONLY | Posix_Files.O_DIRECTORY | Posix_Files.O_NOFOLLOW | Posix_Files.O_CLOEXEC);
        if root < 0 return problem(.IO, "cannot open extraction directory");

        defer Posix_Files.close(root);

        for e, i: a.entries {
            path := names[i];
            if !path.count continue;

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
                } else if e.kind == .SYMLINK {
                    if Posix_Files.symlinkat(temp_c_string(links[i]), parent, component) != 0 return problem(.IO, "cannot create link", e.offset, e.name);
                } else if e.kind == .HARDLINK {
                    if Posix_Files.linkat(root, temp_c_string(links[i]), parent, component, 0) != 0 return problem(.IO, "cannot create hard link", e.offset, e.name);
                } else {
                    fd := Posix_Files.openat(parent, component, Posix_Files.O_WRONLY | Posix_Files.O_CREAT | Posix_Files.O_EXCL | Posix_Files.O_NOFOLLOW | Posix_Files.O_CLOEXEC, cast(u32) 420);
                    if fd < 0 return problem(.IO, "cannot create extraction file", e.offset, e.name);

                    error := copy_entry(a, i, Archive_Writer.{ data = *fd, write_proc = extraction_write });

                    if error.kind == .NONE && e.mode != 0 && Posix_Files.fchmod(fd, cast(Posix_Types.mode_t) (e.mode & 0x1FF)) != 0 {
                        error = problem(.IO, "cannot set the file's permissions", e.offset, e.name);
                    }

                    Posix_Files.close(fd);
                    if error.kind != .NONE return error;
                }

                at = end + 1;
            }
        }

        return .{};
    } else #if OS == .WINDOWS {
        return extract_with_file_calls(a, dest_dir, names, links);
    } else return problem(.UNSUPPORTED, "extraction needs macOS, Linux or Windows");
}

#scope_module
// What a path under `dest_dir` may hold. No file system takes a longer path in one piece and no real tree is as deep.
MAX_PATH_BYTES :: 65535;
MAX_PATH_DEPTH :: 2048;

#if OS == .MACOS || OS == .IOS || OS == .LINUX {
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

// `name` without `.` parts and doubled slashes; empty when that leaves nothing. False for a name that could leave the folder.
safe_name :: (name: string) -> string, bool {
    if !name.count || name[0] == #char "/" return "", false;

    out: String_Builder;

    defer free_buffers(*out);
    at: s64;
    written := false; // asking the builder for its length walks it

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
            if written append(*out, "/");
            append(*out, part);
            written = true;
        }

        at = end + 1;
    }

    if !written return "", true;

    return builder_to_string(*out), true;
}

// The places the archive makes, as a tree: node 0 is `dest_dir` and every name under a node is one child. A check steps
// from node to node, so it never reads a path's leading folders again for each folder below them.
Path_Node :: struct {
    parent: s64;
    depth: s64; // names between `dest_dir` and here
    entry: s64 = -1; // the entry that has this path; -1 for a folder that only holds others
    has_children: bool;
}

Path_Step :: struct {
    parent: s64;
    name: string;
}

step_hash :: (step: Path_Step) -> u64 {
    return Digest.combine(Digest.fx_hash(step.parent), Digest.xxh64(step.name));
}

step_equal :: (a: Path_Step, b: Path_Step) -> bool {
    return a.parent == b.parent && a.name == b.name;
}

Path_Tree :: struct {
    nodes: [..] Path_Node;
    children: Map.Map(Path_Step, s64, hash = step_hash, equal = step_equal); // the names point into the added paths
}

// The node of `path`, a result of [safe_name], added with its folders when missing.
add_path :: (tree: *Path_Tree, path: string) -> s64 {
    node: s64;
    start: s64;

    for end: 0..path.count {
        if end < path.count && path[end] != #char "/" continue;

        child, added := Map.entry(*tree.children, .{ node, slice(path, start, end - start) });

        if added {
            child.* = tree.nodes.count;
            tree.nodes[node].has_children = true;
            array_add(*tree.nodes, .{ parent = node, depth = tree.nodes[node].depth + 1 });
        }

        node = child.*;
        start = end + 1;
    }

    return node;
}

// The entry at `path`; -1 when there is none.
find_entry_at :: (tree: *Path_Tree, path: string) -> s64 {
    node: s64;
    start: s64;

    for end: 0..path.count {
        if end < path.count && path[end] != #char "/" continue;

        child := Map.find(*tree.children, .{ node, slice(path, start, end - start) });
        if !child return -1;

        node = child.*;
        start = end + 1;
    }

    return tree.nodes[node].entry;
}

// Whether the symlink target `target`, read from the folder that holds the node `link`, stays inside the extraction
// folder: relative, no `\`, `:` or NUL, and never a `..` above the folder.
//
// A `..` after a name in the target goes above wherever that name leads, which is only known when it is a folder this
// archive makes: anything else may be a link, under this spelling or another, so it is refused. Links followed on the way
// down were each checked the same way.
link_stays_inside :: (tree: *Path_Tree, entries: [] Archive_Entry, link: s64, target: string) -> bool {
    if !target.count || target[0] == #char "/" return false;

    node := tree.nodes[link].parent;
    walked := tree.nodes[node].depth; // names between the extraction folder and where the target has led
    own := walked; // the leading ones that are the link's own folders
    unknown := false; // the target has left the tree, below `node`
    at: s64;

    while at <= target.count {
        end := at;

        while end < target.count && target[end] != #char "/" {
            c := target[end];
            if c == 0 || c == #char "\\" || c == #char ":" return false;
            end += 1;
        }

        part := slice(target, at, end - at);

        if part == ".." {
            if !walked return false;

            if walked > own {
                if unknown return false;

                entry := tree.nodes[node].entry;
                folder := tree.nodes[node].has_children || (entry >= 0 && entries[entry].kind == .DIRECTORY);
                if !folder return false;
            } else {
                own -= 1;
            }

            walked -= 1;
            node = tree.nodes[node].parent;
        } else if part.count && part != "." {
            walked += 1;

            if !unknown {
                child := Map.find(*tree.children, .{ node, part });
                if child node = child.*;
                else unknown = true;
            }
        }

        at = end + 1;
    }

    return true;
}

// `name` without its first `count` folders, in a new string; empty when nothing is left.
strip_leading :: (name: string, count: int) -> string {
    at: s64;
    left := count;

    while left > 0 {
        while at < name.count && name[at] != #char "/" at += 1;
        if at >= name.count return "";

        at += 1;
        left -= 1;
    }

    if at >= name.count return "";

    return copy_string(slice(name, at, name.count - at));
}

#if OS == .WINDOWS {
    Fs :: #import "Extensions/File";

    extraction_write_stream :: (data: *void, bytes: [] u8) -> bool {
        return !Fs.failed(Fs.write(cast(*Fs.Stream) data, bytes));
    }

    // The same extraction through `Extensions/File`: each place is checked with `stat` (no link followed) just before it is made.
    extract_with_file_calls :: (a: *Archive, dest_dir: string, names: [] string, links: [] string) -> Archive_Error {
        root := dest_dir;

        if !Fs.is_directory(root) return problem(.IO, "cannot open extraction directory");

        for e, i: a.entries {
            path := names[i];
            if !path.count continue;

            current := root;
            at: s64;

            while at < path.count {
                end := at;
                while end < path.count && path[end] != #char "/" end += 1;

                current = Fs.join(current, slice(path, at, end - at));
                last := end >= path.count;

                if !last || e.kind == .DIRECTORY {
                    info, failure := Fs.stat(current, follow_links = false);

                    if Fs.failed(failure) {
                        if Fs.failed(Fs.make_dir(current)) return problem(.IO, "cannot create folder", e.offset, e.name);
                    } else if info.kind != .DIRECTORY {
                        return problem(.IO, "a link or file is in the way", e.offset, e.name);
                    }
                } else if e.kind == .SYMLINK {
                    if Fs.failed(Fs.make_link(current, links[i])) return problem(.IO, "cannot create link", e.offset, e.name);
                } else if e.kind == .HARDLINK {
                    if Fs.failed(Fs.make_hard_link(Fs.join(root, links[i]), current)) return problem(.IO, "cannot create hard link", e.offset, e.name);
                } else {
                    stream, failure := Fs.open(current, .CREATE_NEW);
                    if Fs.failed(failure) return problem(.IO, "cannot create extraction file", e.offset, e.name);

                    error := copy_entry(a, i, Archive_Writer.{ data = *stream, write_proc = extraction_write_stream });
                    closed := Fs.close(*stream);

                    if error.kind != .NONE return error;
                    if Fs.failed(closed) return problem(.IO, "cannot write extraction file", e.offset, e.name);
                }

                at = end + 1;
            }
        }

        return .{};
    }
}
