// test: only(.WINDOWS)
#import "Basic";
#import "String";
F :: #import "File";
Windows_Api :: #import "internal/bindings/windows-api";

// A path written with the 8.3 names Windows keeps (a temporary folder is `C:\Users\NAME~1\...` on many machines) is made
// absolute with the names a program is told elsewhere, as a path that exists is on other targets.
main :: () {
    folder := "absolute-path-a-long-folder-name";

    assert(F.make_directory_if_it_does_not_exist(folder));
    defer F.delete_directory(folder);

    wide: [64] u16;

    for 0..folder.count - 1 wide[it] = folder[it];

    short: [64] u16;
    count := Windows_Api.GetShortPathNameW(wide.data, short.data, short.count);

    assert(count > 0 && count < short.count);

    text: [64] u8;

    for 0..count - 1 text[it] = cast(u8) short[it];

    path, ok := F.get_absolute_path(string.{ count, text.data });

    defer free(path);
    assert(ok);
    assert(ends_with(path, "/absolute-path-a-long-folder-name"), path);
    print("ok\n");
}

// Ours: Windows 8.3 short names are the file system's own, so the case has no public source.
//= stdout
//| ok
