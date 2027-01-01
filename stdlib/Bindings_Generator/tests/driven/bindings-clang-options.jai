#import "Basic";
B :: #import "Bindings_Generator";

Native_Search :: #import "Extensions/System";
Native_Compiler :: #import "Compiler";

#run Native_Compiler.compiler_add_library_search_directory(Native_Search.output_directory());
native :: #library "developer_tools_options";
check_options :: (options: *B.CXIndexOptions) -> u32 #foreign native "developer_tools_check_options";

// Windows gives the `unsigned` bit fields a whole `unsigned`, and the other systems the two bytes after the two `u8`.
#if OS == .WINDOWS {
    #assert size_of(B.CXIndexOptions) == 32;
    #assert offset_of(B.CXIndexOptions, "PreambleStoragePath") == 16;
    #assert offset_of(B.CXIndexOptions, "InvocationEmissionPath") == 24;
} else {
    #assert size_of(B.CXIndexOptions) == 24;
    #assert offset_of(B.CXIndexOptions, "PreambleStoragePath") == 8;
    #assert offset_of(B.CXIndexOptions, "InvocationEmissionPath") == 16;
}

#assert align_of(B.CXIndexOptions) == 8;

main :: () {
    options: B.CXIndexOptions;

    assert(options.Size == 0 && options.__bitfield == 0 && options.PreambleStoragePath == null);
    options.Size = cast(u32) size_of(B.CXIndexOptions);

    for mask: 0..7 {
        options.__bitfield = 0xa5a0;
        B.set_ExcludeDeclarationsFromPCH(*options, (mask & 1) != 0);
        B.set_DisplayDiagnostics(*options, (mask & 2) != 0);
        B.set_StorePreamblesInMemory(*options, (mask & 4) != 0);
        assert(options.__bitfield == (0xa5a0 | cast(type_of(options.__bitfield)) mask));
        assert(B.get_ExcludeDeclarationsFromPCH(options) == ((mask & 1) != 0));
        assert(B.get_DisplayDiagnostics(options) == ((mask & 2) != 0));
        assert(B.get_StorePreamblesInMemory(options) == ((mask & 4) != 0));
        assert(check_options(*options) == cast(u32) mask);
        B.set_ExcludeDeclarationsFromPCH(*options, false);
        B.set_DisplayDiagnostics(*options, false);
        B.set_StorePreamblesInMemory(*options, false);
        assert(options.__bitfield == 0xa5a0);
    }

    options.__bitfield = 0;
    B.set_StorePreamblesInMemory(*options, true);
    index := B.clang_createIndexWithOptions(*options);

    assert(index != null);
    B.clang_disposeIndex(index);
    print("ok\n");
}
