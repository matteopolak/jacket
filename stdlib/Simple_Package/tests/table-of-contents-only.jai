// test: args("$TEMP")
// A package file can be opened for its table of contents alone: the entries know their names, sizes and offsets,
// and the payloads stay in the file for the caller to read later.
#import "Basic";
P :: #import "Simple_Package";
F :: #import "File";
H :: #import "Hash_Table";

main :: () {
    args := get_command_line_arguments();

    assert(args.count == 2);
    path := sprint("%/toc-only.simp", args[1]);

    defer free(path);
    creator: P.Create_Package;

    P.init(*creator);
    defer P.deinit(*creator);
    P.add(*creator, "mid", .[1, 2, 3, 4]);
    P.add(*creator, "zeta", .[9]);
    assert(P.write(*creator, path));

    bytes, read_ok := F.read_entire_file(path);

    assert(read_ok);
    defer free(bytes);

    package: P.Load_Package;
    loaded, package_back := P.load_table_of_contents_only(path);

    assert(loaded);
    package = package_back;
    assert(package.table_of_contents.number_of_entries == 2);
    assert(package.entries.count == 2);

    found, zeta := H.table_find(*package.lookup, "zeta");

    assert(found && zeta.size_of_entry == 1 && zeta.data.count == 0);
    assert(bytes[zeta.offset_from_start_of_file] == 9);

    found_mid, mid := H.table_find(*package.lookup, "mid");

    assert(found_mid && mid.size_of_entry == 4 && mid.offset_from_start_of_file == 64);
    assert(bytes[mid.offset_from_start_of_file + 3] == 4);
    H.deinit(*package.lookup);
    array_free(package.entries);
    free(package.data.data);

    missing, empty := P.load_table_of_contents_only(tprint("%/absent.simp", args[1]));

    assert(!missing && empty.data.data == null && empty.entries.count == 0);
    assert(F.file_delete(path));
    print("ok\n");
}

// Cites: [@jai-toolbox/assets, module.jai:67]
//= stdout
//| ok
