# File

`Extensions/File` covers files, folders and paths in one import, so a program that uses it has no need for `File` or `File_Utilities`. Writing a file replaces it in one step:

```jai
#import "Basic";
F :: #import "Extensions/File";

main :: () {
    folder, _ := F.make_temp_dir("notes-");
    defer F.remove_temp_dir(*folder);

    path := F.join(folder.path, "todo.txt");
    F.write_text(path, "water the plants\n");
    F.write_text(path, "call the bank\n", .APPEND);

    text, failure := F.read_text(path);
    defer free(text);

    if F.failed(failure) {
        print("%\n", F.describe(failure));
    } else {
        print("%", text);
    }

    _, missing := F.read_text(F.join(folder.path, "nope.txt"));
    print("%\n", missing.error);
}
```

```text
water the plants
call the bank
NOT_FOUND
```

`write_text` writes a new file beside the target, syncs it and renames it over the target, so a reader finds the old content or the new one and never half of each. The other write modes are `.IN_PLACE`, `.APPEND` and `.CREATE_NEW`. If the path is a symbolic link, the link stays and the file it leads to is written, and links that lead back to themselves fail with `LOOP`.

A call that can fail returns an `Fs_Failure` as its last result, holding the kind of failure in `error` (`NOT_FOUND`, `EXISTS`, `DENIED` and so on), the system's own number in `code`, and the `path` you passed. Nothing is logged. `failed` tells you whether there is an error and `describe` turns it into a line of text. Paths are UTF-8 and written with `/`, and on Windows `\` is also accepted.

`read_text` and `read_all` allocate from `context.allocator` and stop at 1 GiB unless you pass `max_size`, failing with `TOO_LARGE`. `read_lines` returns the lines without their endings, to be freed with `free_lines`, and `strip_bom` drops a UTF-8 byte order mark, which reading keeps.

## Reading and writing in pieces

`open` gives a `Stream`, which has the usual `read`, `write`, `seek` (from `.START`, `.CURRENT` or `.END`, a `Seek_From`) and `size`, plus two that save bookkeeping: `read_at` reads from an offset and leaves the position where it was, and `read_line` returns one line at a time until the file ends.

```jai
#import "Basic";
F :: #import "Extensions/File";

main :: () {
    folder, _ := F.make_temp_dir("log-");
    defer F.remove_temp_dir(*folder);

    path := F.join(folder.path, "events.log");
    F.write_text(path, "start\nstop\nstart\n");

    log, _ := F.open(path);
    defer F.close(*log);

    header: [5] u8;
    F.read_at(*log, header, 11);
    print("%\n", cast(string) header);

    count := 0;
    while true {
        line, more := F.read_line(*log);
        if !more break;
        count += 1;
    }

    length, _ := F.size(*log);
    print("% lines, % bytes\n", count, length);
}
```

```text
start
3 lines, 17 bytes
```

`flush` hands buffered bytes to the system, which makes them visible to other readers, while `sync` asks the device to keep them (`fsync`, or `FlushFileBuffers` on Windows). A new file also needs `sync_directory` on its folder before its name is safe from a power cut, and on macOS `fsync` doesn't wait for the drive's own cache. `truncate` cuts or zero-extends a file without moving the position.

## Standard input

`standard_input` is a `Stream` of what is typed at the keyboard or piped into the program. `read_line` gives one line at a time, without its ending, and `false` when the input ends: Ctrl+D on Linux and macOS, Ctrl+Z and Enter in a Windows console.

```jai
#import "Basic";
F :: #import "Extensions/File";

main :: () {
    input, failure := F.standard_input();

    if F.failed(failure) return;

    print("Your name? ");

    name, ok := F.read_line(*input);

    if ok print("Hello, %.\n", name);
}
```

It fails with `UNSUPPORTED` on wasm.

## Folders

`list` returns the entries of a folder as paths relative to it, in byte order, so the result is the same on every machine. It lists only direct children unless you ask for `recursive`, and can leave hidden names out or stop after `limit` entries, telling you in a third result whether it cut anything off. `walk` visits the same entries through a callback that can skip a folder or stop, and `glob` picks entries by pattern:

```jai
#import "Basic";
F :: #import "Extensions/File";

main :: () {
    folder, _ := F.make_temp_dir("tree-");
    defer F.remove_temp_dir(*folder);

    for string.["src/main.jai", "src/parse/lex.jai", "notes.md"] {
        path := F.join(folder.path, it);
        F.make_dir(F.parent(path), parents = true);
        F.write_text(path, "");
    }

    entries, _ := F.list(folder.path, .{ recursive = true });
    defer F.free_entries(entries);
    for entries print("% ", it.path);
    print("\n");

    sources, _ := F.glob(folder.path, "**/*.jai");
    defer F.free_entries(sources);
    for sources print("% ", it.path);
    print("\n");
}
```

```text
notes.md src/main.jai src/parse/lex.jai 
src/main.jai src/parse/lex.jai 
```

In a pattern `*` is any run of characters within one name, `?` is one character and a part that is exactly `**` is any number of folders. `*` also matches names that start with a dot. A pattern with neither `/` nor `**` looks only at the folder's own children.

Links to folders are listed and never entered, so a walk can't loop, and a folder that can't be read doesn't end a walk: the rest is visited and the first failure comes back at the end. `remove_tree` and `copy_tree` never follow links either. `copy_tree` skips links and special files and refuses to copy a folder into itself.

`copy` and `move` fail with `EXISTS` unless you pass `overwrite`. `move` checks that the target is free before renaming, so another program can create it in between, and a folder can't be moved across volumes. `replace` moves one file over another in a single step, which is the last step if you write a file safely by hand. `copy` gives the new file the original's permissions, and with `overwrite` it writes into the file a link leads to, while `move`, `replace` and `copy_tree` take the place of the link. `erase` removes one file, link or empty folder, and `trash` moves something to the user's trash (`~/.Trash` on macOS, the freedesktop trash with its `info` record on Linux; Windows has none and fails with `UNSUPPORTED`, unless you name a trash folder yourself).

## Watching a folder

`#import "File_Watcher"` reports changes to the files in a folder, on Linux, macOS and Windows. Add folders with `add_directories`, then call `process_changes` from your own loop to run the callback for each change:

```jai,skip_on(wasm)
#import "Basic";
#import "File_Watcher";
F :: #import "Extensions/File";

on_change :: (watcher: *File_Watcher(bool), change: *File_Change, seen: *bool) {
    if F.file_name(change.full_path) != "notes.txt" return;

    print("changed: notes.txt\n");
    seen.* = true;
}

main :: () {
    folder, _ := F.make_temp_dir("watched-");
    defer F.remove_temp_dir(*folder);

    seen: bool;
    watcher: File_Watcher(bool);
    assert(init(*watcher, on_change, *seen));
    defer deinit(*watcher);

    assert(add_directories(*watcher, folder.path));
    F.write_text(F.join(folder.path, "notes.txt"), "hello");

    for 1..100 {
        process_changes(*watcher);
        if seen break;

        sleep_milliseconds(20);
    }
}
```

```text
changed: notes.txt
```

Subfolders are watched too. Changes to one path within 0.1 seconds arrive as one `File_Change`, with their `events` combined.

## Paths

The path procedures work on text and don't touch the disk, apart from `absolute`, which needs the working folder. Their results are in temporary storage, so copy what you keep:

```jai
#import "Basic";
F :: #import "Extensions/File";

main :: () {
    path := F.join("build", "out", "..", "report.tar.gz");
    print("%\n", F.normalize(path));
    print("% % %\n", F.file_name(path), F.stem(path), F.extension(path));
    print("%\n", F.with_extension(path, "zip"));
    print("% %\n", F.is_within("build/out", "build"), F.is_within("builds", "build"));
}
```

```text
build/report.tar.gz
report.tar.gz report.tar gz
build/out/../report.tar.zip
true false
```

There are also `parent`, `components`, `relative_to` and `is_absolute`. To find a user's folders use `home_directory`, `config_directory` and `cache_directory`, which follow the conventions of each system (`XDG_CONFIG_HOME` or `.config`, `Library/Application Support`, `APPDATA`, and likewise for caches) and create nothing. `executable_path` names the running program's file, in temporary storage like the path results above, and `temp_root` the folder for temporary files.

## Temporary files, locks and mappings

`make_temp_file` and `make_temp_dir` create something with a new name each time, private to your user where the system has owners, and nothing removes it until you call `remove_temp_file` or `remove_temp_dir`. `make_temp_dir` returns a `Temp_Dir`, whose `path` field names the folder, and `remove_temp_dir` takes a pointer to it.

A lock belongs to an open stream and covers the whole file. `lock` waits for it and `try_lock` answers straight away, and either ends with `unlock` or `close`:

```jai
#import "Basic";
F :: #import "Extensions/File";

main :: () {
    folder, _ := F.make_temp_dir("lock-");
    defer F.remove_temp_dir(*folder);

    path := F.join(folder.path, "state.lock");
    F.write_text(path, "");

    first, _ := F.open(path, .READ_WRITE);
    second, _ := F.open(path, .READ_WRITE);
    defer F.close(*first);
    defer F.close(*second);

    got, _ := F.try_lock(*first);
    also, _ := F.try_lock(*second);
    print("% %\n", got, also);

    F.unlock(*first);
    also, _ = F.try_lock(*second);
    print("%\n", also);
}
```

```text
true false
true
```

A `.SHARED` lock goes with other shared locks and an `.EXCLUSIVE` one, the default, goes with none. On Unix locks are advisory, ordering only the programs that ask, and on Windows they are mandatory. In the interpreter a lock that another stream holds fails at once, since nothing could release it while the program waits.

`map` makes the bytes of a whole file available as `mapping.data` without reading them first, read-only unless you pass `writable`, in which case `flush_mapping` writes your changes back and `unmap` releases it. Don't shrink a file while it's mapped.

## Metadata and links

`stat` returns the kind, size, modification time (nanoseconds since 1970) and permissions of a path, following links unless you say `follow_links = false`, and `exists`, `is_file` and `is_directory` answer the common questions. Permissions are the `chmod` bits, written in hex because Jai has no octal literal, so `0x1A4` is `0o644`. Windows has only a read-only flag and reports `0x124` for a read-only file and `0x1B6` for any other, and `set_permissions` looks only at the owner's write bit.

`make_link`, `make_hard_link` and `read_link` work with links, `same_file` tells whether two paths lead to one file, `set_modified` sets the modification time and `disk_space` reports the total, free and available bytes of a volume. Making a symbolic link on Windows needs developer mode or an administrator.

## Platforms

The module runs on Linux, macOS, Windows, WebAssembly (WASI) and the interpreter's sandboxed files. On wasm `map` returns `UNSUPPORTED`, and `set_modified`, `set_permissions`, `same_file`, `disk_space`, `executable_path` and the lock and link calls don't exist, so code that uses them doesn't compile. In the interpreter's wasm sandbox `open` with `.CREATE_NEW` doesn't refuse an existing file, because its `fopen` ignores the `x` mode; `Extensions/Wasi_Runtime` honours it.

On Windows paths past 260 characters work here and in `File` and `File_Utilities`, but the current folder and a new program keep that limit: `set_working_directory` returns `false` for such a folder, and `Process` fails to start a program whose own path or working directory is that long.

## Older module names

`File_Ops`, `Directory_List`, `File_Map` and `Environment`'s `temp_directory` were folded into this module:

| Old | New |
| --- | --- |
| `file_truncate`, `file_sync` | `truncate`, `sync` on a `Stream` |
| `replace_file`, `sync_directory` | `replace`, `sync_directory` |
| `list_directory`, `visit_directory`, `free_listing` | `list`, `walk`, `free_entries` |
| `unmap_entire_file` | `unmap` on the result of `map` (for the public `map_entire_file_start`, use `map_entire_file_end`) |
| `temp_directory`, `resolve_temp_directory` | `temp_root`, `resolve_temp_root` |
