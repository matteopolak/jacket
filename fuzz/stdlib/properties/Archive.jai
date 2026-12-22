#import "File";
#import "File_Utilities";
#import "Sort";
#import "String";

// Small limits so hostile sizes fail with `.LIMIT` instead of asking the fuzzer's machine for gigabytes.
archive_limits :: () -> Target.Archive_Limits {
    limits: Target.Archive_Limits;
    limits.max_archive = 1 << 20;
    limits.max_metadata = 1 << 16;
    limits.max_entries = 64;
    limits.max_entry = 1 << 18;
    limits.max_total = 1 << 20;

    return limits;
}

// Reads every entry of an archive and releases it: nothing may crash or leak.
archive_read_all :: (bytes: [] u8, format: Target.Archive_Format) -> entries: int, ok: bool {
    archive, error := Target.read_archive(bytes, format, archive_limits());

    if error.kind != .NONE return 0, false;

    defer Target.free(*archive);

    for archive.entries {
        assert(it.size >= 0 && it.compressed_size >= 0, "entry sizes are not negative");
        assert(it.offset >= 0 && it.offset <= bytes.count || format == .TAR_GZIP, "an entry starts inside the archive");

        data, read_error := Target.read_entry(*archive, it_index);
        failed := read_error.kind != .NONE;

        if !failed {
            assert(data.bytes.count == it.size || it.kind != .FILE, "a read entry has the size the index states");
            Target.free(*data);
        }
    }

    return archive.entries.count, true;
}

// Arbitrary bytes read as every format never crash, and every entry of what is accepted reads or fails cleanly.
fuzz_archive_read :: (r: *Rng) {
    input := gen(r, string);
    bytes: [] u8 = .{ input.count, input.data };

    archive_read_all(bytes, .ZIP);
    archive_read_all(bytes, .TAR);
    archive_read_all(bytes, .TAR_GZIP);
}

// A valid archive with a few bytes damaged: the reader fails cleanly or still returns consistent entries.
fuzz_archive_damaged :: (r: *Rng) {
    items: [..] Target.Archive_Item;
    items.allocator = temp;

    for 0..below(r, 3) {
        item: Target.Archive_Item;
        item.name = tprint("entry%.txt", it);
        content := gen(r, string);

        item.data = .{ content.count, content.data };

        if chance(r, 4) {
            item.name = tprint("dir%/", it);
            item.kind = .DIRECTORY;
            item.data = .[];
        }

        item.method = ifx chance(r, 2) then .STORED else .DEFLATE;
        array_add(*items, item);
    }

    format := cast(Target.Archive_Format) below(r, 3);
    bytes, error := Target.encode_archive(items, format, archive_limits());

    if error.kind != .NONE return;

    defer free(bytes.data);

    for 1..1 + below(r, 4) {
        if bytes.count == 0 break;
        bytes[below(r, bytes.count)] ^= cast(u8) (1 << cast(u8) below(r, 8));
    }

    if chance(r, 4) bytes.count = below(r, bytes.count + 1);

    archive_read_all(bytes, format);
}

// What an archive writes reads back: names, kinds, payloads and links, for ZIP, TAR and gzipped TAR.
fuzz_archive_round_trip :: (r: *Rng) {
    items: [..] Target.Archive_Item;
    items.allocator = temp;

    for 0..below(r, 4) {
        item: Target.Archive_Item;
        item.name = tprint("path/entry%.bin", it);
        data := gen(r, string);

        item.data = .{ data.count, data.data };
        item.mtime = below(r, 2000000000);
        item.method = ifx chance(r, 2) then .STORED else .DEFLATE;

        if chance(r, 5) {
            item.name = tprint("folder%/", it);
            item.kind = .DIRECTORY;
            item.data = .[];
        }

        array_add(*items, item);
    }

    format := cast(Target.Archive_Format) below(r, 3);
    bytes, error := Target.encode_archive(items, format, archive_limits());

    assert(error.kind == .NONE, "items with plain names encode");
    defer free(bytes.data);

    archive, read_error := Target.read_archive(bytes, format, archive_limits());

    assert(read_error.kind == .NONE, "what was written reads");
    defer Target.free(*archive);

    assert(archive.entries.count == items.count, "every entry comes back");

    for items {
        entry := archive.entries[it_index];

        assert(entry.name == it.name, "the name survives");
        assert(entry.kind == it.kind, "the kind survives");

        if it.kind != .FILE continue;

        data, data_error := Target.read_entry(*archive, it_index);

        assert(data_error.kind == .NONE, "the payload reads");
        defer Target.free(*data);

        assert(data.bytes.count == it.data.count, "the payload has its size");
        expected := it.data;
        for i: 0..expected.count - 1 assert(data.bytes[i] == expected[i], "the payload survives");
    }
}

// Name parts an extraction must refuse or normalise: climbs, absolute paths, separators and
// drive letters, empty and `.` components, and repeats.
EXTRACT_PARTS :: string.["a", "b", "a/b", "..", ".", "", "/", "\\", "c:", "a\\b", "x\0y", "dir", "dir/", "a/../b", "../a", "/etc", "a//b", "./a"];

// The path `extract` writes an entry to, when its name is one it accepts: relative, never climbing
// out, with no `\`, `:` or NUL (`.` and empty components dropped).
extract_path :: (item: Target.Archive_Item) -> string, bool {
    if item.name.count == 0 || item.name[0] == #char "/" return "", false;

    parts: [..] string;
    parts.allocator = temp;

    for split(item.name, "/",, temp) {
        if it == ".." return "", false;
        for c: cast([] u8) it if c == 0 || c == #char "\\" || c == #char ":" return "", false;
        if it.count && it != "." array_add(*parts, it);
    }

    // Only a folder may stand for the destination itself.
    if parts.count == 0 return "", item.kind == .DIRECTORY;

    return join(..parts, "/",, temp), true;
}

// What `extract` must accept, after the files `earlier`: a file or folder with a safe name, a
// symbolic link whose target stays inside the destination, or a hard link to an earlier file.
// The targets generated here are `a`, and `../outside`, which stays inside only from a subfolder.
extract_oracle :: (item: Target.Archive_Item, earlier: [] string) -> string, bool {
    path, safe := extract_path(item);
    if !safe return "", false;

    if item.kind == .SYMLINK return path, item.link == "a" || contains(path, "/");

    if item.kind == .HARDLINK {
        for earlier if it == item.link return path, true;
        return "", false;
    }

    return path, true;
}

Extract_Found :: struct {
    files: [..] string;
    directories: [..] string;
    symlinks: int;
}

extract_visit :: (info: *File_Visit_Info, found: *Extract_Found) {
    if info.is_symlink found.symlinks += 1;

    // A link to a folder is one entry to count and to delete, not a folder.
    if info.is_directory && !info.is_symlink array_add(*found.directories, copy_temporary_string(info.full_name));
    else array_add(*found.files, copy_temporary_string(info.full_name));
}

extract_tree :: (dir: string) -> Extract_Found {
    found: Extract_Found;
    found.files.allocator = temp;
    found.directories.allocator = temp;
    visit_files(dir, true, *found, extract_visit, visit_directories = true, follow_directory_symlinks = false);

    return found;
}

// Removes `dir` and everything under it, deepest first.
extract_remove :: (dir: string) {
    found := extract_tree(dir);

    for found.files file_delete(it);

    quick_sort(found.directories, (a: string, b: string) -> s64 {
        return b.count - a.count;
    });
    for found.directories delete_directory(it);

    delete_directory(dir);
}

EXTRACT_JAIL :: "archive-extract-jail";
EXTRACT_DEST :: "archive-extract-jail/dest";

// Extraction of hostile names (climbs, absolute paths, separators, duplicates, links, a file used
// as a folder) into a fresh folder: nothing is written outside it, only link entries make links; when a name is refused nothing is
// written at all (every entry is checked first); and what is written is exactly the safe entries,
// with their payloads.
fuzz_archive_extract :: (r: *Rng) {
    format := cast(Target.Archive_Format) below(r, 3);
    items: [..] Target.Archive_Item;
    items.allocator = temp;

    for 0..below(r, 5) {
        item: Target.Archive_Item;
        builder: String_Builder;

        for 0..below(r, 3) append(*builder, EXTRACT_PARTS[below(r, EXTRACT_PARTS.count)]);

        item.name = builder_to_string(*builder,, temp);
        if chance(r, 3) item.name = tprint("%/%", item.name, EXTRACT_PARTS[below(r, EXTRACT_PARTS.count)]);
        if chance(r, 4) && items.count item.name = items[below(r, items.count)].name;

        content := gen(r, string);

        item.data = .{ content.count, content.data };
        item.method = ifx chance(r, 2) then .STORED else .DEFLATE;

        if chance(r, 4) {
            item.kind = .DIRECTORY;
            item.data = .[];
        } else if format != .ZIP && chance(r, 6) {
            item.kind = ifx chance(r, 2) then Target.Archive_Kind.SYMLINK else .HARDLINK;
            item.link = ifx chance(r, 2) then "../outside" else "a";
            item.data = .[];
        }

        array_add(*items, item);
    }

    bytes, error := Target.encode_archive(items, format, archive_limits());

    if error.kind != .NONE return;

    defer free(bytes.data);
    archive, read_error := Target.read_archive(bytes, format, archive_limits());

    if read_error.kind != .NONE return;

    defer Target.free(*archive);
    assert(archive.entries.count == items.count, "every entry is indexed");

    extract_remove(EXTRACT_JAIL);
    assert(make_directory_if_it_does_not_exist(EXTRACT_DEST, recursive = true), "the destination is made");
    defer extract_remove(EXTRACT_JAIL);

    limits := archive_limits();
    limits.max_ratio = 1 << 40;
    result := Target.extract(*archive, EXTRACT_DEST, limits);

    jail := extract_tree(EXTRACT_JAIL);
    dest := extract_tree(EXTRACT_DEST);

    assert(jail.files.count == dest.files.count && jail.directories.count == dest.directories.count + 1, "nothing is written outside the destination");

    // The paths `extract` must write, and whether any entry has to be refused.
    expected: [..] string;
    expected.allocator = temp;
    files: [..] string;
    files.allocator = temp;
    links := 0;
    refused := false;

    for items {
        path, safe := extract_oracle(it, files);
        if !safe {
            refused = true;
            continue;
        }

        if it.kind == .FILE array_add(*files, path);
        if it.kind == .SYMLINK links += 1;
        if it.kind != .DIRECTORY array_add(*expected, path);
    }

    if refused assert(result.kind != .NONE, "an unsafe entry is refused");

    if result.kind == .PATH || result.kind == .DUPLICATE || result.kind == .LIMIT {
        assert(dest.files.count == 0 && dest.directories.count == 0, "a refused archive writes nothing");
        return;
    }

    assert(result.kind == .NONE, "an archive of safe, distinct entries extracts");
    assert(dest.files.count == expected.count, "every file and link entry is written once");
    assert(dest.symlinks == links && jail.symlinks == links, "only symbolic link entries make links, inside the destination");

    for items {
        path, safe := extract_path(it);
        if !safe || it.kind != .FILE continue;

        text, ok := read_entire_file(tprint("%/%", EXTRACT_DEST, path),, temp);

        assert(ok, "an extracted file is where its name says");
        assert(text == string.{ it.data.count, cast(*u8) it.data.data }, "an extracted file holds its payload");
    }
}
