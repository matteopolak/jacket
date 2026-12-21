// A package file that is empty, cut off, signed wrongly, or whose table of contents does not fit is refused when its
// table of contents alone is read: one error is logged and the package comes back empty.
#import "Basic";
P :: #import "Simple_Package";
F :: #import "File";

reports: int;

count_errors :: (message: string, data: *void, info: Log_Info) {
    if (info.common_flags & .ERROR) != 0 reports += 1;
}

// The bytes of a one-entry package, from a writer run in a file.
make_valid :: () -> string {
    creator: P.Create_Package;

    P.init(*creator);
    defer P.deinit(*creator);
    P.add(*creator, "only", .[7, 8, 9]);

    path := "simple-package-toc-valid.simp";

    assert(P.write(*creator, path));
    bytes, ok := F.read_entire_file(path);

    assert(ok);
    assert(F.file_delete(path));

    return bytes;
}

try_file :: (label: string, bytes: string) {
    path := "simple-package-toc-reject.simp";

    assert(F.write_entire_file(path, bytes));
    defer F.file_delete(path);

    before := reports;

    context.logger = count_errors;
    loaded, package := P.load_table_of_contents_only(path);

    context.logger = null;
    print("% loaded=% entries=% errors=%\n", label, loaded, package.entries.count, reports - before);
}

main :: () {
    valid := make_valid();

    defer free(valid);

    // The magic is the first four bytes, the version the next four, and the offset of the table of contents the u64 at 16.
    bad_magic := copy_string(valid);

    defer free(bad_magic);
    bad_magic.data[0] = 0;
    try_file("bad magic", bad_magic);

    newer := copy_string(valid);

    defer free(newer);
    newer.data[4] = 2;
    try_file("newer version", newer);

    before_header := copy_string(valid);

    defer free(before_header);
    before_header.data[16] = 8;
    for 17..23 before_header.data[it] = 0;

    try_file("table inside the header", before_header);

    past_end := copy_string(valid);

    defer free(past_end);
    past_end.data[18] = 1;
    try_file("table past the end", past_end);

    offset := cast(s64) valid.data[16] + 256 * cast(s64) valid.data[17];
    bad_table := copy_string(valid);

    defer free(bad_table);
    bad_table.data[offset] = 0;
    try_file("table with another signature", bad_table);

    cut := valid;
    cut.count = offset + 10;
    try_file("table cut short", cut);

    try_file("header cut short", .{ 10, valid.data });
    try_file("empty", "");

    // A folder can be opened but not read.
    folder := "simple-package-toc-folder";

    assert(F.make_directory_if_it_does_not_exist(folder));
    before := reports;

    context.logger = count_errors;
    loaded, package := P.load_table_of_contents_only(folder);

    context.logger = null;
    print("folder loaded=% entries=% errors=%\n", loaded, package.entries.count, reports - before);
    assert(F.delete_directory(folder));
    print("ok\n");
}

// Ours: the table-of-contents reader of Simple_Package rejects what init_from_memory rejects.
//= stdout
//| bad magic loaded=false entries=0 errors=1
//| newer version loaded=false entries=0 errors=1
//| table inside the header loaded=false entries=0 errors=1
//| table past the end loaded=false entries=0 errors=1
//| table with another signature loaded=false entries=0 errors=1
//| table cut short loaded=false entries=0 errors=1
//| header cut short loaded=false entries=0 errors=1
//| empty loaded=false entries=0 errors=1
//| folder loaded=false entries=0 errors=1
//| ok
