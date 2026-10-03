#if OS == .WINDOWS {
    #import "Basic";
    C :: #import "Check";
    #import "internal/developer-tools/porting-check-options";
    #import "Compiler";

    #run {
        options: Porting_Check_Options;

        assert(!options.skip_imports);
        assert(options.arrays_in_calls);
        assert(options.arrays_in_assignments);
        assert(options.small_integer_sums);
        fixed: Code_Node;
        fixed.type = type_info([4] u8);
        assert(C.is_of_fixed_array_type(*fixed));
        fixed.type = type_info([] u8);
        assert(!C.is_of_fixed_array_type(*fixed));
        module: Message_Import;
        module.module_type = .USER;
        file: Message_File;
        file.enclosing_import = *module;
        fixed.enclosing_load = *file;
        assert(!C.should_skip(*fixed, options));
        options.skip_imports = true;
        assert(C.should_skip(*fixed, options));
        module.module_type = .MAIN_PROGRAM;
        assert(!C.should_skip(*fixed, options));
    }
}
