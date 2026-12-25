# Archive

`Extensions/Archive` reads and writes ZIP, TAR and gzipped TAR, and extracts into a folder without following or creating a link that leaves it. Every call takes limits, so a hostile archive fails instead of exhausting memory.

```jai
#import "Basic";
#import "Extensions/Archive";

main :: () {
    items := Archive_Item.[
        .{ name = "notes/", kind = .DIRECTORY },
        .{ name = "notes/hello.txt", data = cast([] u8) "hello", method = .DEFLATE },
    ];
    bytes, error := encode_archive(items, .ZIP);
    assert(error.kind == .NONE);
    defer free(bytes.data);

    archive, failure := read_archive(bytes);
    assert(failure.kind == .NONE);
    defer free(*archive);
    for entry, index: archive.entries print("% % %\n", index, entry.name, entry.size);

    payload, entry_error := read_entry(*archive, "notes/hello.txt");
    assert(entry_error.kind == .NONE);
    defer free(*payload);
    print("%\n", cast(string) payload.bytes);
}
```

```text
0 notes/ 0
1 notes/hello.txt 5
hello
```

## Reading

`read_archive` takes a byte view or an `Archive_Source`, a read-at callback over a source of known size (short reads are fine), and works out whether it has ZIP, gzip or TAR from the first bytes unless you say. It indexes names and metadata separately from payloads, and `read_entry` and `copy_entry` then take an entry's index or name (`find_entry` returns the index of a name, or -1), with `read_entry` verifying the ZIP CRC and exact decoded size. The source has to stay unchanged and alive until you release the index and every borrowed view: stored entries read from a byte view borrow it, and those read from a seekable source allocate only their payload. `copy_entry` streams stored data to an `Archive_Writer` in 64 KiB pieces, but a DEFLATE entry buffers its compressed and decoded bytes, and a gzipped TAR the whole decoded container, since Deflate has no incremental codec. `free` releases indexes and entries, while an `Archive_Error` owns nothing (a static message and an entry name in temporary storage) and `error_text` renders it.

ZIP is read from the central directory, checking local names, sizes, CRCs and data descriptors, with ZIP64 (a header with two ZIP64 extra records is `INVALID`), stored and raw DEFLATE entries, and names in UTF-8 when bit 11 is set and CP437 otherwise. Overlapping local records are rejected before anything is expanded, encryption, other methods and multi-disk archives return `UNSUPPORTED`, and timestamps aren't decoded. A symlink in a ZIP made on Unix has its target in `link`; ZIP links are never written.

A ZIP entry's `mtime` is written as its DOS date and time, in UTC, and to the second in the extended timestamp field when it fits 32 bits. Reading takes the extended field, else the DOS date and time as UTC, and gives 0 for the first day of 1980, which is what an item without a time gets. Some programs store local time in the DOS fields, so an entry of theirs without the extended field is off by the zone.

TAR covers ustar prefixes, pax `path`, `linkpath`, `size` and fractional `mtime`, and GNU long names and links, ignoring unknown pax keys and rejecting GNU sparse ones. Global pax values apply to the entries after them. An empty value deletes the keyword, which in a global header forgets the earlier value and in a local one also hides it for that entry. Links, directories and device entries take up no payload, and special files can be listed but not extracted.

## Writing

`write_archive` takes byte views and writes to an `Archive_Writer` without seeking, buffering one compressed entry and the central directory, while `encode_archive` buffers the whole output and returns bytes to release with `free(bytes.data)`. An `Archive_Writer` is a pointer and a `write_proc(data, bytes) -> bool`, so it needs no I/O layer, and writing to an [`Io`](io-engine.md) file or socket is a `write_proc` that forwards to `Io.write`. TAR output is ustar with pax for long paths and large sizes; long link targets and times outside the ustar range are rejected.

## Extracting

`extract(*archive, dest_dir, limits, strip_components)` unpacks into an existing directory. A failure can leave earlier files, or part of one, so extract into a new directory and delete it if extraction fails.

Before anything is created, a preflight rejects absolute paths, backslashes, UNC paths, colons and drive letters, NULs, `..` components, duplicate normalized paths and files used as folders, and rechecks the limits. A symlink has to be relative and stay inside the folder when read from where it is (`..` may follow a name only when the archive makes that folder), a hard link has to name a file entry that comes earlier, and nothing may go below a link. An unsafe entry fails with `PATH` before anything is written, and nested archives aren't unpacked. A folder entry for the destination itself (`./`) is skipped. `strip_components` drops leading folders from names and hard link targets, as `tar --strip-components` does (a symlink's target is created as written), and a TAR entry's permission bits (`Archive_Entry.mode`, at most `0o777`) are applied.

On macOS and Linux, `extract` pins directory descriptors and uses `openat` with `O_NOFOLLOW`, and creates files with `O_EXCL`, so existing files are never replaced and existing symlinks can't redirect it. On Windows the same checks are made just before each write with [`File`](file.md) calls, so no other program should change the folder meanwhile, and creating a link needs the right to. wasm returns `UNSUPPORTED` before writing anything, though everything that works on buffers works there for all three formats.

## Limits

`Archive_Limits` is nonnegative, with a positive ratio. Raise them only for large archives you trust.

| Limit | Default |
| --- | --- |
| Archive input or output | 1 GiB |
| Metadata | 16 MiB |
| Entries | 100,000 |
| Bytes per entry | 256 MiB |
| Total decoded payload | 1 GiB |
| Compression ratio | 1,032 |

Gzip decoding bounds the decoded TAR by the archive and total limits.

`extract` also refuses, with `LIMIT`, a path longer than 65,535 bytes or of more than 2,048 names, and a symlink target longer than 65,535 bytes. `Archive_Limits` doesn't change these.

## Simple_Package

`free_package(*pack)` releases what reading a package with `Simple_Package` allocated, since a `Load_Package` has no deinitializer: the entries, the lookup table and, for a package read by `init_from_file`, the file's bytes in `package.data`. Bytes you passed to `init_from_memory` stay yours, which the reader records in `owns_data`, and a new reader that allocates `data` has to set it. Entry names and payload views point into `package.data` and dangle afterwards.

```jai fragment
pack: Load_Package;
assert(init_from_file(*pack, "assets.pack"));
free_package(*pack);
```
