# File_Map

`#import "Extensions/File_Map"` adds `unmap_entire_file`, which releases the `Map_File_Info` that `File`'s `map_entire_file_start` returns.

```jai
#import "File";
#import "Extensions/File_Map";

info, ok := map_entire_file_start("notes.txt");
if ok unmap_entire_file(*info);
```

## What `unmap_entire_file` releases

- On Windows it unmaps the view, closes the mapping and closes the file.
- Elsewhere it frees the text that `map_entire_file_start` read into memory.
- It leaves `info.data` empty; do not use the old bytes afterwards.
- A failure to unmap is logged through `context.logger` and `info.data` keeps its value.

Calling it on the result of a failed `map_entire_file_start` is safe: there is nothing to release.
