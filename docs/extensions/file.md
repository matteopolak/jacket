# File

`#import "Extensions/File"` is the one module for files, folders and paths. Code that uses it does not need `File` or `File_Utilities`.

```jai
F :: #import "Extensions/File";

folder, _ := F.make_temp_dir("example-");
defer F.remove_temp_dir(*folder);

path := F.join(folder.path, "state.txt");
failure := F.write_text(path, "new content");   // replaces atomically
if F.failed(failure) print("%\n", F.describe(failure));

text, _ := F.read_text(path);
defer free(text);
```

Every call that can fail returns an `Fs_Failure`: `error` says why (`NOT_FOUND`, `EXISTS`, `DENIED`, ...), `code` is the system's own number and `path` is the path you gave. `F.failed(f)` is true when it holds an error. Nothing is logged. Paths are UTF-8 with `/` (Windows also accepts `\` as input).

| Area | Procedures |
| --- | --- |
| Whole files | `read_all`, `read_text`, `read_lines`, `write_all`, `write_text`, `write_builder`, `strip_bom` |
| Streams | `open`, `close`, `read`, `read_exact`, `read_at`, `read_line`, `write`, `write_string`, `seek`, `position`, `size`, `truncate`, `flush`, `sync`, `sync_directory` |
| Metadata | `stat`, `exists`, `is_file`, `is_directory`, `working_directory`, `same_file`, `set_modified`, `set_permissions`, `make_link`, `make_hard_link`, `read_link`, `disk_space` (the last six not on wasm) |
| Changing | `make_dir`, `erase`, `remove_tree`, `copy`, `copy_tree`, `move`, `replace`, `trash` |
| Listing | `list` and `free_entries`, `walk` |
| Paths | `join`, `parent`, `file_name`, `stem`, `extension`, `with_extension`, `components`, `normalize`, `relative_to`, `is_within`, `is_absolute`, `absolute` |
| Temporary | `temp_root`, `make_temp_file`, `make_temp_dir`, `remove_temp_file`, `remove_temp_dir` |
| Mapping | `map`, `flush_mapping`, `unmap` |
| Patterns | `glob`, `glob_match` |
| Places | `home_directory`, `config_directory`, `cache_directory`, `executable_path` (not on wasm) |

## What each one promises

- `write_all` and `write_text` write a new file beside the target, sync it and rename it over the target, so a reader finds the old content or the new. A symbolic link at the path stays: the file it leads to is replaced, or created when nothing is there, and links that loop fail with `LOOP`. `copy` with `overwrite` does the same; `move`, `replace` and `copy_tree` replace the link itself. `Write_Mode` also has `IN_PLACE`, `APPEND` and `CREATE_NEW`.
- `flush` only lets other readers see the bytes. `sync` asks the device to keep them (`fsync`, or `FlushFileBuffers` on Windows). A new file needs `sync_directory` on its folder for the name to survive. On macOS `fsync` does not wait for the drive's cache.
- `replace` moves a file over another in one step. Both paths must be on one volume. A missing source fails and leaves the target alone.
- `truncate` cuts or zero-extends; the position does not move.
- `list` and `walk` give paths relative to the folder, in byte order, the same on every machine. A folder's own entry comes right before what is inside it. Links to folders are listed and never entered. `walk` can skip a folder or stop; a failure while reading one folder does not end the walk and is returned at the end.
- `remove_tree` and `copy_tree` never follow links. `copy_tree` skips links and special files and refuses to copy a folder into itself.
- `trash` moves a file or folder to the user's trash (`~/.Trash` on macOS, the freedesktop trash on Linux, with its `info` record). Windows has no trash folder to move into and fails with `UNSUPPORTED`. Pass a folder to use another trash.
- `move` checks that the target is free before it renames, so another program can still create it in between. A folder cannot be moved across volumes.
- `make_temp_file` and `make_temp_dir` make something new each time, private to your user where the system has owners. Remove them with `remove_temp_file` and `remove_temp_dir`.
- `map` maps a whole file. `unmap` releases it. A writable mapping reaches the file; `flush_mapping` waits for that.

- `glob` lists what matches a pattern: `*` is any run inside one name, `?` one character, `**` any number of folders. `*` also matches names that start with a dot. A pattern without `/` or `**` looks only at the folder's children.
- `config_directory` and `cache_directory` name the folder (`XDG_CONFIG_HOME` / `.config`, `Library/Application Support`, `APPDATA` and so on); they do not create it.

- `Info.permissions` is the `chmod` bits (`0x1A4` is `0o644`, in hex because Jai has no octal literal). `copy` gives the copy the original's. Windows has only a read-only flag: a file shows `0x124` (read-only) or `0x1B6`, and `set_permissions` looks only at the owner's write bit.
- `set_modified` takes nanoseconds since 1970, like `Info.modified_ns`; the file system may keep less. `same_file` compares the device and file number, so a hard link or a path through `..` is the same file.
- `make_link` makes a symbolic link holding text you choose (a relative one is read from the link's folder, and it may name nothing yet). `read_link` gives that text, `stat(path, follow_links = false)` and `list` report such a path as `LINK`, and `remove_tree` removes the link, never what it points at. On Windows making a link needs the right to (developer mode or an administrator), and the Windows link code has been type-checked only.
- `disk_space` gives the `total`, `free` and `available` bytes of the volume holding a path; `available` is what an ordinary program may write, which is less than `free` where the system keeps a reserve.
- `lock` waits for a lock on an open stream, `try_lock` returns `false` instead of waiting when another stream or program holds a conflicting one, and `unlock` or `close` gives it up. `.SHARED` locks go together and an `.EXCLUSIVE` one (the default) goes with none. The lock covers the whole file. On Unix it is advisory: it orders programs that all ask for it. On Windows it is mandatory, and the Windows code has been type-checked only. In the interpreter a lock that another stream holds fails at once, because nothing could release it during a wait.
- `set_modified`, `set_permissions`, `same_file`, `disk_space`, the lock calls and the link calls do not exist on wasm: using them there is a compile error, not a fallback.

## Where it runs

Linux, macOS, Windows, WebAssembly (WASI) and the interpreter's sandboxed files. `map` is not available on wasm and returns `UNSUPPORTED`. The Windows code is checked by the compiler for the Windows target; it has not been run on a Windows machine. In the interpreter's wasm sandbox `open` with `CREATE_NEW` does not refuse an existing file, because its `fopen` ignores the `x` mode; `Extensions/Wasi_Runtime` honours it.

## Moved here

`File_Ops`, `Directory_List`, `File_Map` and `Environment`'s `temp_directory` are gone. The old names map like this:

| Old | New |
| --- | --- |
| `file_truncate`, `file_sync` | `truncate`, `sync` on a `Stream` |
| `replace_file`, `sync_directory` | `replace`, `sync_directory` |
| `list_directory`, `visit_directory`, `free_listing` | `list`, `walk`, `free_entries` |
| `unmap_entire_file` | `unmap` on the result of `map`; for the public `map_entire_file_start`, use `map_entire_file_end` |
| `temp_directory`, `resolve_temp_directory` | `temp_root`, `resolve_temp_root` |
