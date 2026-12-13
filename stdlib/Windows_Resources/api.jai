// Sets the icon of the executable `exe_filename` from the `.ico` file `icon_filename`.
//
// Returns false when the icon file can't be read, when `resource_id` is outside 0 to 65535, or when the
// executable can't be updated. See [set_icon_by_data] for the resource layout and the other arguments.
// Sources: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:12:22], [@jblow-2018-02-05-super-stream-sunday-launcher-box-2, 2:57:39], [@creikey/fastcord, build.jai:306]
set_icon_by_filename :: (exe_filename: string, icon_filename: string, resource_id: s32 = 2, delete_existing_resources := false) -> bool {
    bytes, read_ok := Files.read_entire_file(icon_filename);
    if !read_ok return false;
    defer B.free(bytes);
    return set_icon_by_data(exe_filename, bytes, resource_id, delete_existing_resources);
}

// Sets the icon of the executable `exe_filename` from the contents of an `.ico` file.
//
// Writes one icon resource per image in the file, numbered from `resource_id`, and a group resource
// with ID `resource_id`. Nothing checks for collisions with resources already in the executable.
// Returns false and logs when `icon_data` is not a valid ICO, when `resource_id` is outside 0 to 65535,
// or when the update fails.
//
// - exe_filename: the executable to modify, in place.
// - icon_data: the bytes of the `.ico` file.
// - resource_id: the ID of the icon group resource. The default is 2.
// - delete_existing_resources: removes every existing resource from the executable first, not only icons.
// Sources: [@davidcolson/photon, build.jai:109], [@luisthiamnye/butterytaskbar2, first.jai:141], [@zaddish/better-ss, first.jai:71]
set_icon_by_data :: (exe_filename: string, icon_data: string, resource_id: s32 = 2, delete_existing_resources := false) -> bool {
    if resource_id < 0 || resource_id > 65535 {
        B.log_error("Icon resource ID is outside the supported numeric range: %", resource_id);
        return false;
    }

    return write_icon_resources(exe_filename, icon_data, cast(u16) resource_id, cast(u16) resource_id, 1033, delete_existing_resources);
}

// Embeds the manifest that [generate_manifest] makes for `options` into the executable `exe_filename`.
//
// Returns false and logs when `resource_id` is outside 0 to 65535 or the update fails. Other resources
// of the executable are kept. The default `resource_id` is 1.
// Sources: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:12:22], [@jblow-2018-02-05-super-stream-sunday-launcher-box-2, 2:57:39], [@davidcolson/photon, build.jai:112]
add_manifest_to_executable :: (exe_filename: string, options: Manifest_Options, resource_id: s32 = 1) -> bool {
    if resource_id < 0 || resource_id > 65535 {
        B.log_error("Manifest resource ID is outside the supported numeric range: %", resource_id);
        return false;
    }

    xml := generate_manifest(options);
    if xml.count == 0 return false;

    defer B.free(xml);

    return write_manifest_resource(exe_filename, xml, cast(u16) resource_id, 1033);
}

// Makes the program being compiled a Windows GUI program that doesn't open a console.
//
// Adds `/SUBSYSTEM:windows` and `/ENTRY:mainCRTStartup` to the linker arguments of workspace `w`, where
// -1 means the current workspace. Call it from a `#run` while building. Without a console, standard
// output goes nowhere unless the program attaches to one.
// Sources: [@jblow-stream-2022-01-01-making-value-people, 0:04:26], [@davidcolson/photon, source/platform_windows.jai:120], [@ivo-balbaert/the_way_to_jai, examples/33/33.2C_simp_window.jai:10]
disable_runtime_console :: (w: Workspace = -1) {
    options := C.get_build_options(w);

    defer B.array_free(options.import_path);
    arguments := ([] string).{ options.additional_linker_arguments.count + 2, cast(*string) B.alloc((options.additional_linker_arguments.count + 2) * size_of(string)) };

    B.assert(arguments.data != null, "linker argument allocation failed");
    // Compiler Build_Options retains its argument slice; keep the backing allocation
    // for the compiler process lifetime instead of invalidating it on return.
    B.array_add(*linker_argument_storage, arguments);
    for argument, index: options.additional_linker_arguments arguments[index] = argument;

    arguments[arguments.count - 2] = "/SUBSYSTEM:windows";
    arguments[arguments.count - 1] = "/ENTRY:mainCRTStartup";
    options.additional_linker_arguments = arguments;
    C.set_build_options(options, w);
}

#scope_file
linker_argument_storage: [..][] string;

Files :: #import "File";
C :: #import "Compiler";
