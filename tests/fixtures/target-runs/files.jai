#import "Basic";
#import "File";
#import "File_Utilities";

check :: () -> bool {
    assert(write_entire_file("probe_dir.txt", "hello"));
    data, ok := read_entire_file("probe_dir.txt");

    assert(ok && data == "hello");
    _, folder_read := read_entire_file(".");

    assert(!folder_read, "a folder was read as a file");
    assert(is_directory(".") && !is_directory("probe_dir.txt"));
    exists := file_exists(".");

    assert(exists);
    assert(make_directory_if_it_does_not_exist("probe_sub"));
    assert(write_entire_file("probe_sub/a", "a"));
    count := 0;
    visit :: (info: *File_Visit_Info, count: *int) {
        count.* += 1;
    }

    visit_files("probe_sub", true, *count, visit);
    full, found := get_absolute_path("probe_sub");

    assert(found && full.count > "probe_sub".count);
    assert(count >= 1);
    assert(file_delete("probe_sub/a"));
    assert(file_delete("probe_dir.txt"));
    print("files ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}
