// The procedures of the module that need no workspace: path joining and naming, the linker
// arguments, and copying next to the output. The settings and the workspace procedures are tested
// through whole builds in crates/jaic-cli/tests/build_profile.rs.

#import "Basic";
#import "File";
#import "Compiler";
#import "Extensions/Testing";
#import "Extensions/Build_Profile";
System :: #import "Extensions/System";

join_path_skips_empty_parts_and_double_separators :: (t: *Test) {
    push_allocator(temp);
    expect_equal(join_path(), "");
    expect_equal(join_path("a"), "a");
    expect_equal(join_path("a", "b", "c"), "a/b/c");
    expect_equal(join_path("a/", "b"), "a/b");
    expect_equal(join_path("a\\", "b"), "a\\b");
    expect_equal(join_path("", "", "b", ""), "b");
    expect_equal(join_path("/", "usr"), "/usr");
} @test

output_file_name_adds_the_extension_the_target_expects :: (t: *Test) {
    push_allocator(temp);
    options: Build_Options;
    options.output_executable_name = "game";

    options.os_target = .LINUX;
    expect_equal(output_file_name(options), "game");

    options.os_target = .WINDOWS;
    options.output_type = .EXECUTABLE;
    expect_equal(output_file_name(options), "game.exe");
    options.output_type = .DYNAMIC_LIBRARY;
    expect_equal(output_file_name(options), "game.dll");
    options.output_type = .STATIC_LIBRARY;
    expect_equal(output_file_name(options), "game.lib");
    options.output_type = .OBJECT_FILE;
    expect_equal(output_file_name(options), "game");

    options.os_target = .WASM;
    options.output_type = .EXECUTABLE;
    expect_equal(output_file_name(options), "game.wasm");
    options.output_type = .STATIC_LIBRARY;
    expect_equal(output_file_name(options), "game.a");
    options.output_type = .OBJECT_FILE;
    expect_equal(output_file_name(options), "game");
    options.output_type = .NO_OUTPUT;
    expect_equal(output_file_name(options), "game");
} @test

output_file_name_keeps_a_name_that_has_an_extension_or_is_not_asked_to_add_one :: (t: *Test) {
    push_allocator(temp);
    options: Build_Options;
    options.os_target = .WINDOWS;
    options.output_type = .EXECUTABLE;

    options.output_executable_name = "game.bin";
    expect_equal(output_file_name(options), "game.bin");

    // A dot in a folder name, or one that starts the file name, is no extension.
    options.output_executable_name = "v1.2/game";
    expect_equal(output_file_name(options), "v1.2/game.exe");
    options.output_executable_name = ".game";
    expect_equal(output_file_name(options), ".game.exe");

    options.output_executable_name = "game";
    options.append_executable_filename_extension = false;
    expect_equal(output_file_name(options), "game");
} @test

output_file_joins_the_output_folder_and_the_name :: (t: *Test) {
    push_allocator(temp);
    options: Build_Options;
    options.output_executable_name = "game";
    options.os_target = .WINDOWS;
    options.output_type = .EXECUTABLE;

    options.output_path = "target/out";
    expect_equal(output_file(options), "target/out/game.exe");
    options.output_path = "target/out/";
    expect_equal(output_file(options), "target/out/game.exe");
    options.output_path = "";
    expect_equal(output_file(options), "game.exe");
} @test

strip_symbols_turns_debug_information_off_for_the_target :: (t: *Test) {
    push_allocator(temp);
    options: Build_Options;
    options.os_target = .LINUX;
    options.emit_debug_info = .DEFAULT;
    strip_symbols(*options);

    expect(options.emit_debug_info == .NONE);
    expect_equal(options.additional_linker_arguments.count, 1);
    expect_equal(options.additional_linker_arguments[0], "-Wl,-s");

    macos: Build_Options;
    macos.os_target = .MACOS;
    strip_symbols(*macos);
    expect_equal(macos.additional_linker_arguments.count, 2);
    expect_equal(macos.additional_linker_arguments[0], "-Wl,-S");
    expect_equal(macos.additional_linker_arguments[1], "-Wl,-x");

    // Windows has no symbol table to strip: only the debug information goes (so no PDB).
    windows: Build_Options;
    windows.os_target = .WINDOWS;
    strip_symbols(*windows);
    expect(windows.emit_debug_info == .NONE);
    expect_equal(windows.additional_linker_arguments.count, 0);
} @test

add_linker_arguments_appends_in_order :: (t: *Test) {
    push_allocator(temp);
    options: Build_Options;

    add_linker_arguments(*options);
    expect_equal(options.additional_linker_arguments.count, 0);

    add_linker_arguments(*options, "-lm");
    add_linker_arguments(*options, "-lz", "-lpthread");

    expect_equal(options.additional_linker_arguments.count, 3);
    expect_equal(options.additional_linker_arguments[0], "-lm");
    expect_equal(options.additional_linker_arguments[1], "-lz");
    expect_equal(options.additional_linker_arguments[2], "-lpthread");
} @test

apply_build_profile_leaves_the_fields_it_does_not_own :: (t: *Test) {
    push_allocator(temp);

    // The build's settings exist only at compile time, so the options are made there.
    kept :: #run () -> bool {
        options: Build_Options;
        options.output_executable_name = "kept";
        options.os_target = .LINUX;
        apply_build_profile(*options);

        return options.output_executable_name == "kept" && options.os_target == .LINUX;
    } ();

    expect(kept);

    level :: #run build_settings().opt_level;

    expect(level >= 0 && level <= 3);
} @test

copy_next_to_output_copies_a_file_and_a_folder_with_what_is_in_it :: (t: *Test) {
    push_allocator(temp);
    root := tprint("%/build-profile-test", System.output_directory());
    source := tprint("%/source", root);
    output := tprint("%/out", root);

    make_directory_if_it_does_not_exist(tprint("%/assets/deep", source), recursive = true);
    write_entire_file(tprint("%/logo.txt", source), "logo");
    write_entire_file(tprint("%/assets/a.txt", source), "alpha");
    write_entire_file(tprint("%/assets/deep/b.txt", source), "beta");

    options: Build_Options;
    options.output_path = output;

    expect(copy_next_to_output(options, tprint("%/logo.txt", source)));
    expect(copy_next_to_output(options, tprint("%/logo.txt", source), "docs"));
    expect(copy_next_to_output(options, tprint("%/assets", source), "."));

    read :: (path: string) -> string {
        text, ok := read_entire_file(path);
        assert(ok, "% was not copied", path);
        return text;
    }

    expect_equal(read(tprint("%/logo.txt", output)), "logo");
    expect_equal(read(tprint("%/docs/logo.txt", output)), "logo");
    expect_equal(read(tprint("%/assets/a.txt", output)), "alpha");
    expect_equal(read(tprint("%/assets/deep/b.txt", output)), "beta");

    delete_directory(root);
} @test
