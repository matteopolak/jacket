// A program that declares its own copy of `Build_Options` from before `optimization_level`,
// `modules_search_path_array` and `backend` existed still gets and sets the options.
#import "Basic";
C :: #import "Compiler";

LLVM :: struct {
    command_line: [] string;
    bitcode_optimization_setting: u32;
    machine_code_optimization_setting: u32;
    target_system_triple: string;
    target_system_cpu: string;
    target_system_features: string;
    enable_tail_calls: bool;
    enable_loop_unrolling: bool;
    enable_slp_vectorization: bool;
    enable_loop_vectorization: bool;
    preserve_debug_info: bool;
    merge_functions: bool;
    disable_inlining: bool;
    disable_mem2reg: bool;
    enable_split_modules: bool;
    function_sections: bool;
    output_bitcode: bool;
    output_llvm_ir: bool;
    output_bitcode_before_optimizations: bool;
    output_llvm_ir_before_optimizations: bool;
}

Minimum :: struct {
    major: s32;
    minor: s32;
}

Build_Options :: struct {
    output_type: u32;
    output_executable_name: string;
    output_path: string;
    intermediate_path: string;
    entry_point_name: string;
    append_executable_filename_extension: bool;
    shorten_filenames_in_error_messages: bool;
    temporary_storage_size: s32;
    runtime_support_definitions: u8;
    interactive_bytecode_debugger: bool;
    compile_time_command_line: [] string;
    additional_linker_arguments: [] string;
    use_custom_link_command: bool;
    disable_redzone: bool;
    enable_frame_pointers: bool;
    llvm_options: LLVM;
    os_target: Operating_System_Tag;
    cpu_target: CPU_Tag;
    minimum_os_version: Minimum;
    import_path: [] string;
    array_bounds_check: u8;
    cast_bounds_check: u8;
    null_pointer_check: u8;
    arithmetic_overflow_check: u8;
    dead_code_elimination: u8;
    backtrace_on_crash: u8;
    emit_debug_info: u8;
    stack_trace: bool;
}

get_build_options :: (w: Workspace = -1) -> Build_Options #compiler;
set_build_options :: (options: Build_Options, w: Workspace = -1, loc := #caller_location) #compiler;

#run {
    w := C.compiler_create_workspace("own record");
    options := get_build_options(w);

    options.output_executable_name = "own";
    set_build_options(options, w);

    again := get_build_options(w);

    assert(again.output_executable_name == "own");
    C.compiler_destroy_workspace(w);
}

main :: () {
    print("ok\n");
}

// Cites: [@acoto87/war1-jai, main.jai:34]
//= stdout
//| ok
