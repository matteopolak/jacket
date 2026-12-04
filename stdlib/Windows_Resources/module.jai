// Windows executable resources and toolchain discovery: set an icon, embed an application manifest,
// build a GUI program without a console, and find the Windows SDK and the Visual C++ tools.
//
// The module exports nothing on other platforms. It is for build scripts: [set_icon_by_filename],
// [add_manifest_to_executable] and [disable_runtime_console] change the executable or the build,
// and [find_windows_kit_root] and [find_visual_studio_in_a_ridiculous_garbage_way] read the registry.

#if OS == .WINDOWS {
    // Sets the icon of the executable `exe_filename` from the `.ico` file `icon_filename`.
    //
    // Returns false when the icon file can't be read, when `resource_id` is outside 0 to 65535, or when the
    // executable can't be updated. See [set_icon_by_data] for the resource layout and the other arguments.
    // Sources: [@code-72, build.jai:306], [@code-130, first.jai:30], [@code-129, first.jai:23]
    set_icon_by_filename :: Impl.set_icon_by_filename;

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
    // Sources: [@code-85, build.jai:109], [@code-247, first.jai:141], [@code-435, first.jai:71]
    set_icon_by_data :: Impl.set_icon_by_data;

    // Returns the application manifest XML for `options`.
    //
    // The manifest sets the requested execution level, the DPI awareness, the segment heap and the UTF-8
    // active code page, and lists the supported Windows versions. The caller frees the result.
    generate_manifest :: Impl.generate_manifest;

    // Embeds the manifest that [generate_manifest] makes for `options` into the executable `exe_filename`.
    //
    // Returns false and logs when `resource_id` is outside 0 to 65535 or the update fails. Other resources
    // of the executable are kept. The default `resource_id` is 1.
    // Sources: [@code-85, build.jai:112], [@code-247, first.jai:147], [@code-435, first.jai:76]
    add_manifest_to_executable :: Impl.add_manifest_to_executable;

    // Makes the program being compiled a Windows GUI program that doesn't open a console.
    //
    // Adds `/SUBSYSTEM:windows` and `/ENTRY:mainCRTStartup` to the linker arguments of workspace `w`, where
    // -1 means the current workspace. Call it from a `#run` while building. Without a console, standard
    // output goes nowhere unless the program attaches to one.
    // Sources: [@code-176, examples/33/33.2C_simp_window.jai:10], [@code-85, source/platform_windows.jai:120], [@code-325, first.jai:59]
    disable_runtime_console :: Impl.disable_runtime_console;

    // Finds the installed Windows SDK, as `find_windows_kit_root(version)` or `find_windows_kit_root()`.
    //
    // - `find_windows_kit_root(version)` returns the install root stored in the registry value named `version`,
    //   such as `KitsRoot10`, in temporary storage, or an empty string when there is none.
    // - `find_windows_kit_root()` prefers the Windows 10 SDK and falls back to the 8.1 one. It returns the
    //   directory of the newest SDK version and `windows_version` 10 or 8, or `""` and 0 when none is
    //   installed. The string is allocated; the caller frees it.
    // Sources: [@code-155, oldModules/BuildCpp.jai:47], [@code-85, source/language.jai:945], [@code-7, Optimize.jai:94]
    find_windows_kit_root :: Impl.find_windows_kit_root;

    // Finds the x64 Visual C++ runtime library and linker directories.
    //
    // Looks at the installed Visual Studio instances first, then at the registry entries of the 2015 to
    // 2010 releases. Returns empty strings when none has the runtime library. The strings are in temporary
    // storage.
    //
    // - library_path: the directory that holds `vcruntime.lib`.
    // - linker_path: the directory that holds the linker.
    // Sources: [@code-155, oldModules/BuildCpp.jai:45], [@code-85, source/language.jai:939], [@code-7, Optimize.jai:91]
    find_visual_studio_in_a_ridiculous_garbage_way :: Impl.find_visual_studio_in_a_ridiculous_garbage_way;

    // The header of an `.ico` file.
    ICONDIR :: Impl.ICONDIR;

    // One image entry that follows the [ICONDIR] header in an `.ico` file.
    ICONDIRENTRY :: Impl.ICONDIRENTRY;

    // What [generate_manifest] puts in the manifest.
    //
    // - dpi_aware: declares per-monitor DPI awareness; when false the program is declared DPI unaware.
    // - require_administrator: asks Windows to run the program elevated instead of as the invoking user.
    // - use_segment_heap: opts in to the segment heap.
    // Sources: [@code-85, build.jai:111], [@code-53, build.jai:90], [@code-211, first.jai:74]
    Manifest_Options :: Impl.Manifest_Options;
}

#scope_file
#if OS == .WINDOWS Impl :: #import "internal/windows-resources";
