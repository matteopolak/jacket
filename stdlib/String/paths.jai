// The separator a path joined on this platform uses: `\` on Windows and `/` elsewhere.
// Sources: [@jblow-stream-2023-07-12-fix-compiler-bug-then-ship, 2:02:29], [@jblow-stream-2022-02-18-i-took-today-off-do-something, 2:03:01], [@jblow-2022-01-18-game-engine-programming-simple-package-format, 2:49:08]
PATH_SEPARATOR :: #run ifx OS == .WINDOWS then cast(u8) #char "\\" else cast(u8) #char "/";

// The last component of `path`: everything after the last `/` or `\`. Both separators count on every
// platform. The result points into `path`.
//
// ```jai
// assert(path_filename("dir/name.ext") == "name.ext");
// assert(path_filename("dir/") == "");
// ```
// Sources: [@jblow-stream-value, 2:05:04], [@orangelightning219/jai-format, tests/tests.jai:81], [@rubenbala/uppies, build.jai:326]
path_filename :: (path: string) -> string {
    i := scan_last_any(path, "/\\");
    return slice(path, i + 1, path.count);
} @UseResult

// The directory part of `path`, including its trailing separator. Empty when `path` has no separator.
// Both `/` and `\` count on every platform.
//
// ```jai
// assert(path_strip_filename("dir/name.ext") == "dir/");
// assert(path_strip_filename("name.ext") == "");
// ```
// Sources: [@jblow-stream-value, 2:05:04], [@rluba/uniform, first.jai:13], [@orangelightning219/jai-format, tests/tests.jai:10]
path_strip_filename :: (path: string) -> string {
    i := scan_last_any(path, "/\\");
    return slice(path, 0, i + 1);
}

// The extension of the last component of `path`, without the dot, and whether it has one.
//
// A dot at the start of the name does not start an extension, so `.hidden` has none. With several
// dots the last one counts.
//
// ```jai
// ext, found := path_extension("dir/archive.tar.gz");
// assert(found && ext == "gz");
//
// _, hidden := path_extension("dir/.hidden");
// assert(!hidden);
// ```
// Sources: [@jblow-stream-2022-03-16-packaging-situation-plus-tea, 1:28:32], [@jblow-stream-value, 2:05:04], [@evocn/graphics, modules/ctags/module.jai:201]
path_extension :: (path: string) -> (extension: string, found_extension: bool) {
    file := path_filename(path);
    dot := scan_last(file, cast(u8) 46);
    if dot <= 0 return "", false;
    return slice(file, dot + 1, file.count), true;
} @UseResult

// `path` without the extension of its last component and the dot before it. A path with no extension, and
// one that ends in `..`, is returned unchanged. The result points into `path`.
//
// ```jai
// assert(path_strip_extension("dir/name.ext") == "dir/name");
// assert(path_strip_extension("dir.d/name") == "dir.d/name");
// ```
// Sources: [@jblow-stream-value, 2:05:04], [@ahmedqarmout2/raylib-jai, src/lib_builder.jai:174], [@gmoshkin/dotfiles, jai/aliases.jai:41]
path_strip_extension :: (path: string) -> string {
    file := path_filename(path);
    dot := scan_last(file, cast(u8) 46);
    if dot <= 0 || file == ".." return path;
    return slice(path, 0, path.count - file.count + dot);
} @UseResult

// Splits `name` into its directory (with the trailing separator), its name without the extension, the
// extension without the dot, and the name with the extension. All four point into `name`; a missing
// part is empty.
//
// ```jai
// dir, base, ext, file := path_decomp("src/main.jai");
// assert(dir == "src/" && base == "main" && ext == "jai" && file == "main.jai");
// ```
// Sources: [@jblow-2022-01-18-game-engine-programming-simple-package-format, 3:21:29], [@jblow-stream-value, 1:40:37], [@beattiecameron/gltf_parser, module.jai:601]
path_decomp :: (name: string) -> (path: string, basename: string, extension: string, basename_with_extension: string) {
    directory := path_strip_filename(name);
    file := path_filename(name);
    ext, found := path_extension(file);
    base := file;

    // `..` names a folder: it keeps both dots.
    if found && file != ".." base = slice(file, 0, file.count - ext.count - 1);

    return directory, base, ext, file;
}

// The last component of `s` without its extension; the result points into `s`. [path_decomp]
// gives every part at once.
//
// ```jai
// assert(basename("src/main.jai") == "main");
// ```
// Sources: [@gufnz/jai, oldModules/BuildCpp.jai:314], [@rluba/uniform, first.jai:31], [@ahmedqarmout2/raylib-jai, src/lib_builder.jai:316]
basename :: (s: string) -> string {
    return path_strip_extension(path_filename(s));
}

// Replaces every `/` and `\` in `path` with `separator` (the platform's by default), in place. `path` must
// be writable, not a string literal.
//
// ```jai
// path := copy_string("a/b\\c");
// defer free(path);
// path_overwrite_separators(path, #char "/");
// assert(path == "a/b/c");
// ```
// Sources: [@jblow-stream-value, 2:22:56], [@gufnz/jai, updateIncludeVersions.jai:16], [@ahmedqarmout2/raylib-jai, src/lib_builder.jai:135]
path_overwrite_separators :: (path: string, separator: u8 = PATH_SEPARATOR) {
    replace_chars(path, "/\\", separator);
}

// `path` when its extension is already `extension` (without the dot); otherwise a new string with
// `.extension` added. Another extension is kept, so `a.txt` becomes `a.txt.png`.
//
// The result is `path` itself in the first case, which the caller must not free; in the second it is
// allocated with the context allocator and the caller frees it.
//
// ```jai
// same := path_ensure_extension("a.png", "png");
// assert(same == "a.png");
//
// longer := path_ensure_extension("a", "png");
// defer free(longer);
// assert(longer == "a.png");
// ```
// Sources: [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 4:02:56], [@jblow-stream-value, 0:06:08]
path_ensure_extension :: (path: string, extension: string) -> string {
    ext, found := path_extension(path);
    if found && ext == extension return path;
    return join(path, ".", extension);
}

#if OS != .NN_SWITCH2 {
    // Whether `path` is absolute: it starts with `/` elsewhere, or with a drive letter, `:` and a
    // separator on Windows. Not defined on every platform.
    //
    // ```jai
    // #if OS == .WINDOWS assert(is_absolute_path("C:\\dir"));
    // else assert(is_absolute_path("/dir") && !is_absolute_path("dir"));
    // ```
    // Sources: [@jblow-stream-value, 2:10:30], [@davidcolson/photon, source/watcher.jai:132], [@davidcolson/ui, font.jai:79]
    is_absolute_path :: (path: string) -> bool {
        #if OS == .WINDOWS return path.count >= 3 && is_alpha(path[0]) && path[1] == #char ":" && is_any(path[2], "/\\");
        else return path.count > 0 && path[0] == #char "/";
    }
}

// The components one after another with `separator` between them. A trailing separator on a component
// is dropped first, so no separator is doubled. Empty components still add a separator.
//
// The result is allocated with the context allocator and the caller frees it.
//
// ```jai
// path := path_join("a/", "b", "c.txt", separator = #char "/");
// defer free(path);
// assert(path == "a/b/c.txt");
// ```
//
// - separator: goes between the components; the platform's by default.
// Sources: [@exercism/jai, exercises/shared/generator/canonical_data.jai:23], [@irvingwash/mechjet, build.jai:15], [@4iwen/voxerra, engine/ui/asset_browser.jai:427]
path_join :: (components: ..string, separator: u8 = PATH_SEPARATOR) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);

    for part, i: components {
        if i > 0 append(*builder, separator);
        count := part.count;
        if count > 0 && part[count - 1] == separator count -= 1;
        append(*builder, part.data, count);
    }

    assert(!builder.failed, "path_join: out of memory");

    return builder_to_string(*builder);
}
