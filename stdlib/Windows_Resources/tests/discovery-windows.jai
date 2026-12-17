// test: only(.WINDOWS) check_only
#import "Basic";
R :: #import "Windows_Resources";
F :: #import "File";
CSV :: #import "Extensions/Csv";

#assert OS == .WINDOWS;

main :: () {
    args := get_command_line_arguments();

    assert(args.count == 2);
    root10 := R.find_windows_kit_root("KitsRoot10");
    root81 := R.find_windows_kit_root("KitsRoot81");
    selected, version := R.find_windows_kit_root();

    defer free(selected);
    library, linker := R.find_visual_studio_in_a_ridiculous_garbage_way();
    values: [6] string = .[root10, root81, selected, tprint("%", version), library, linker];
    builder: String_Builder;

    defer free_buffers(*builder);

    assert(CSV.write_csv(*builder, values, .{ line_ending = .LF }).kind == .NONE);

    path := sprint("%/windows-discovery.csv", args[1]);

    defer free(path);
    assert(F.write_entire_file(path, *builder));
    print("discovery report written for independent Windows SDK comparison\n");
}

// Cites: [@jblow-stream-2019-01-29-compiler-programming-making-single-file, 4:18:50], [@jblow-stream-2019-01-29-compiler-programming-finishing-visual-studio, 0:22:59]
//= exit 0
