# Rewrite


## Public declaration inventory

- `Single_Rewrite :: struct`
- `File_To_Rewrite :: struct`
- `My_Plugin :: struct`
- `init :: (p: *Metaprogram_Plugin, options: [] string) -> bool`
- `gather :: (p: *Metaprogram_Plugin, message: *Message)`
- `finish :: (p: *Metaprogram_Plugin)`
- `rewrite_one_file :: (my: *My_Plugin, file: *File_To_Rewrite)`
- `make_new_file_data :: (my: *My_Plugin, file: *File_To_Rewrite, sorted: [] *Single_Rewrite) -> string`
- `compare_single_rewrites :: (a: *Single_Rewrite, b: *Single_Rewrite) -> int`


## Public aggregate shapes and enum values

### `File_To_Rewrite`

```jai
File_To_Rewrite :: struct {
    filename: string;

    single_rewrites: [..] Single_Rewrite;

    full_data: string;

    lines: [] string;
}
```
### `My_Plugin`

```jai
My_Plugin :: struct {
    #as using base: Metaprogram_Plugin;


    write_mode := false;
}
```
### `Single_Rewrite`

```jai
Single_Rewrite :: struct {
    l0, c0, l1, c1: s32;

    new_text: string;
}
```
## Contracts and constraints

This plugin scans compiler typechecked code for deprecated dereferences and schedules source rewrites. It sorts edits, reports them, and defaults to read-only operation; writing is an explicit plugin option and modifies source files. Overlapping or stale source locations can prevent a safe rewrite, and file-read failures are logged. Treat write mode as a source mutation workflow and review its planned edits before enabling it.
