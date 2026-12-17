// test: only(.LINUX,.MACOS)
// `dirent.d_type` is an enum of the header's `DT_*` values: `.DIR` names a directory, and the header's integer
// constants and plain integers still compare with it.
#import "Basic";
#import "POSIX";

main :: () {
    directory := opendir(".");

    assert(directory != null, "opendir");
    found := false;

    for 0..1000 {
        entry := readdir(directory);

        if !entry break;

        if to_string(*entry.d_name[0]) != "." continue;

        found = true;
        assert(entry.d_type == .DIR, "'.' is a directory, type %", entry.d_type);
        assert(entry.d_type == DT_DIR, "the macro's constant compares");
        assert(cast(u8) entry.d_type == 4, "so does the integer value");
        assert(entry.d_type != .REG && entry.d_type != .UNKNOWN);
        assert(size_of(type_of(entry.d_type)) == 1, "the member keeps its width");
    }

    closedir(directory);
    assert(found, "'.' is listed");
    print("ok\n");
}

// Ours: POSIX binding generated from the C library headers
//= stdout
//| ok
