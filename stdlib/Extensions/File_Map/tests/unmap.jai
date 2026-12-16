// `unmap_entire_file` gives a read file back and leaves its data empty, and a second call is harmless.
#import "Basic";
F :: #import "File";
M :: #import "Extensions/File_Map";

main :: () {
    path := "file-map-unmap.txt";

    assert(F.write_entire_file(path, "mapped text"));
    defer F.file_delete(path);
    info, ok := F.map_entire_file_start(path);

    assert(ok && info.data == "mapped text");
    M.unmap_entire_file(*info);
    assert(info.data.count == 0);

    missing, found := F.map_entire_file_start("file-map-missing.txt");

    assert(!found);
    M.unmap_entire_file(*missing);
    assert(missing.data.count == 0);
    print("ok\n");
}

//= exit 0
