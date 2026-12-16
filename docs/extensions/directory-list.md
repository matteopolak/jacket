# Directory_List

`#import "Extensions/Directory_List"` lists a folder as sorted, relative paths, can stop early, and says why it failed.

```jai
#import "Extensions/Directory_List";

entries, error, truncated := list_directory("src", .{ recursive = true, skip_hidden_directories = true, limit = 100 });
defer free_listing(entries);

if error == .NOT_FOUND print("no src folder\n");
for entries print("%\n", it);
```

## Options

| Field | Default | Meaning |
| --- | --- | --- |
| `recursive` | `false` | Go into sub-folders. Links to folders are listed but not entered. |
| `include_files` | `true` | Report files, and everything else that is not a folder. |
| `include_directories` | `false` | Report folders too. |
| `skip_hidden_files` | `false` | Leave out files whose name starts with `.`. |
| `skip_hidden_directories` | `false` | Leave out folders whose name starts with `.`, and what is in them. |
| `limit` | `0` | `list_directory` only: the most entries to return; `0` is no limit. |

## Order

The order is the same on every machine: paths are in byte order, so the files of a tree come out as `sort` in the C locale would put them. A folder's own entry comes right before the paths inside it, in the place they sort: `a.txt` comes before the folder `a`, because `a.txt` sorts before `a/b`. Paths are relative to the folder given, with `/` on every target.

## Failures

`List_Error` says why: `NOT_FOUND` (nothing there, or an empty path), `NOT_A_DIRECTORY`, or `UNREADABLE` (the folder, one below it, or an entry in it could not be read). The rest of the tree is still listed, and `list_directory` returns what it found along with the error. `truncated` is `true` when `limit` stopped the listing and there was more.

## Stopping early

`visit_directory(path, options, user_data, proc)` calls `proc(entry, user_data)` for each entry and stops as soon as it returns `false`. The `Directory_Entry` and its strings are valid only during the call.
