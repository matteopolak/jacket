// The records and enums of the compiler API: messages, build options, plugins, the syntax tree and the reports.
//
// The compiler fills these in by member name, so a member only has to exist with a type of the right kind (a number, a
// string, a pointer or an array view). Order and layout are free. `crates/jaic/src/records.rs` lists the record types the
// compiler produces; the enum values that Rust code also uses are checked against this file by
// `crates/jaic/tests/typed_builtin_keys.rs`.

// Messages

// What the compiler tells a metaprogram. `kind` says which of the `Message_*` records below it is.
// Sources: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:50:52], [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js, 0:33:31], [@corruptmemory/jai-wayland, first.jai:293]
Message :: struct {
    kind: Kind;
    workspace: Workspace;

    Kind :: enum u32 {
        UNINITIALIZED :: 0;
        FILE :: 1;
        IMPORT :: 2;
        FAILED_IMPORT :: 3;
        PHASE :: 4;
        // The older name of `PHASE`.
        COMPILATION_PHASE :: 4;
        TYPECHECKED :: 5;
        COMPLETE :: 6;
        DEBUG_DUMP :: 7;
        ERROR :: 8;
        PERFORMANCE_REPORT :: 9;
    }
}

// The older name of [Message].
// Sources: [@kevinw/jai-shooter, first.jai:52], [@nafonso/netrix, build.jai:131]
Compiler_Message :: Message;

// A source file was loaded.
// Sources: [@irvingwash/mechjet, build.jai:220], [@ivo-balbaert/the_way_to_jai, examples/30/30.5_compiler_intercept.jai:32], [@jai-toolbox/rename, module.jai:47]
Message_File :: struct {
    using #as base: Message;
    fully_pathed_filename: string;
    // The import that brought the file in.
    enclosing_import: *Message_Import;
    // The text was added with `add_build_string`, not read from disk.
    from_a_string: bool;
}

// A module was imported.
// Sources: [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 3:13:06], [@jblow-stream-2019-09-04-prematurely-optimizing-left-pad-js, 0:33:31], [@ivo-balbaert/the_way_to_jai, examples/30/30.5_compiler_intercept.jai:36]
Message_Import :: struct {
    using #as base: Message;
    module_name: string;
    fully_pathed_filename: string;
    module_type: Module_Type;

    Module_Type :: enum u32 {
        UNINITIALIZED :: 0;
        PRELOAD :: 1;
        RUNTIME_SUPPORT :: 2;
        MAIN_PROGRAM :: 3;
        USER :: 4;
    }
}

// An `#import` named a module the compiler could not find. Answer it with `provide_import`.
// Sources: [@electro593/jamm, client/modules/JAMM/plugin.jai:182], [@valignatev/hitboxer, build.jai:50], [@nohenry/jai_os, build.jai:53]
Message_Failed_Import :: struct {
    using #as base: Message;
    module_name: string;
    host_module_name: string;
    target_module_name: string;
    status: Status;

    Status :: enum u32 {
        PENDING :: 0;
        PROVIDED :: 1;
        NOT_FOUND :: 2;
    }
}

// The build reached a stage.
// Sources: [@gabrielmfern/forbear, build.jai:468], [@orangelightning219/jai-format, tests/tests.jai:87], [@rubenbala/uppies, build.jai:125]
Message_Phase :: struct {
    using #as base: Message;
    phase: Phase;

    // Set at `PRE_WRITE_EXECUTABLE` and `READY_FOR_CUSTOM_LINK_COMMAND`.
    compiler_generated_object_files: [] string;
    support_object_files: [] string;
    system_libraries: [] string;
    user_libraries: [] string;
    // Set from `PRE_WRITE_EXECUTABLE` on.
    executable_name: string;
    // Set at `POST_WRITE_EXECUTABLE`.
    executable_write_failed: bool;
    // Set at `TYPECHECKED_ALL_WE_CAN`: the declarations still waiting to be type checked, which is none once everything the
    // program reaches is checked.
    num_items_waiting_to_typecheck: s64;
    // Set at `POST_WRITE_EXECUTABLE`; at `READY_FOR_CUSTOM_LINK_COMMAND` the metaprogram sets it to the exit code of its own
    // link command and then calls `compiler_custom_link_command_is_complete`.
    linker_exit_code: s32;

    Phase :: enum u32 {
        ALL_SOURCE_CODE_PARSED :: 0;
        TYPECHECKED_ALL_WE_CAN :: 1;
        ALL_TARGET_CODE_BUILT :: 2;
        PRE_WRITE_EXECUTABLE :: 3;
        POST_WRITE_EXECUTABLE :: 4;
        READY_FOR_CUSTOM_LINK_COMMAND :: 5;
    }
}

// Part of a program was type checked. Each list holds the new items of that kind; `all` holds every one of them.
// Sources: [@jblow-stream-2021-09-16-value, 0:29:03], [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:11:06], [@orangelightning219/jai-format, tests/tests.jai:74]
Message_Typechecked :: struct {
    using #as base: Message;
    declarations: [] Typechecked(Code_Declaration);
    procedure_headers: [] Typechecked(Code_Procedure_Header);
    procedure_bodies: [] Typechecked(Code_Procedure_Body);
    structs: [] Typechecked(Code_Struct);
    others: [] Typechecked(Code_Node);
    all: [] Typechecked(Code_Node);
}

// A type checked item and the nodes inside it.
// Sources: [@tsoding-daily-2026-06-13-ctags-vs-etags, 0:10:05], [@orangelightning219/jai-format, tests/tests.jai:77], [@evocn/graphics, modules/ctags/module.jai:49]
Typechecked :: struct(T: Type) {
    using #as expression: *T;
    subexpressions: [] *Code_Node;
    // The older name of `subexpressions`.
    expressions: [] *Code_Node;
}

// The compiler's own text of a debug dump, sent when a `DEBUG_DUMP` message is requested.
// Sources: [@kolin63/the_way_to_jai, examples/30/30.5_compiler_intercept.jai:68], [@ivo-balbaert/the_way_to_jai, examples/30/30.5_compiler_intercept.jai:68], [@acoto87/jai-modules, meta/module.jai:100]
Message_Debug_Dump :: struct {
    using #as base: Message;
    dump_text: string;
}

// The last message of a workspace.
// Sources: [@corruptmemory/jai-wayland, first.jai:295], [@rubenbala/uppies, build.jai:133], [@corruptmemory/understanding-graphics-apis, first.jai:207]
Message_Complete :: struct {
    using #as base: Message;
    error_code: Completion_Error_Code;
}

// Whether the build of a workspace succeeded, as `Message_Complete.error_code` says.
// Sources: [@nafonso/netrix, build.jai:133]
Completion_Error_Code :: enum u8 {
    NONE :: 0;
    COMPILATION_FAILED :: 1;
}

// The older name of `Message_Complete`.
// Sources: [@nafonso/netrix, build.jai:132]
Compiler_Message_Complete :: Message_Complete;

// Timings and counts of a build, sent once per workspace when `Intercept_Flags` asks for the report.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:29:43], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:01:26], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:49:15]
Message_Performance_Report :: struct {
    using #as base: Message;
    time_report: *Time_Report;
    run_directive_report: *Run_Directive_Report;
    polymorph_report: *Polymorph_Report;
    bytecode_report: *Bytecode_Report;
}

// Seconds spent in each part of the build.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:10:45], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:13:59], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:16:11]
Time_Report :: struct {
    run_directives: float64;
    bytecode_inlining: float64;
    bytecode_generating: float64;
}

// The `#run` directives of a build. `records` is filled only when `reported` is set.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:10:45], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:14:08], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:16:14]
Run_Directive_Report :: struct {
    reported: bool;
    records: [] Record;
}

// The polymorphic procedures of a build. `records` is filled only when `reported` is set.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:26:41], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:59:42], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:16:11]
Polymorph_Report :: struct {
    num_solves_invoked: s64;
    num_solves_used: s64;
    reported: bool;
    records: [] Record;
}

// One entry of a `Run_Directive_Report` (`callee`, `num_stalls`, `elapsed_time`) or of a `Polymorph_Report` (the rest).
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:26:41], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:13:59], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:16:11]
Record :: struct {
    // The procedure a `#run` called, the seconds it took and how often it waited for other code.
    callee: *Code_Procedure_Header;
    num_stalls: s64;
    elapsed_time: float64;

    // The polymorphic procedure, how many calls it had, how many were answered without solving the types again, and its
    // instances.
    source: *Code_Procedure_Header;
    num_call_sites: s64;
    num_deduplications_by_constants: s64;
    num_deduplications_by_bytecode: s64;
    distinct_polymorphs: [] Distinct_Polymorph;
}

// One instance of a polymorphic procedure and the place it was first called from.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:26:41], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:59:42], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:49:15]
Distinct_Polymorph :: struct {
    polymorphed: *Code_Procedure_Header;
    location: *Source_Code_Location;
}

// Instruction counts of the generated bytecode.
// Sources: [@valigo-2025-02-02-jai-metaprogramming-detecting-implicit, 0:29:43], [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:01:26], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:14:35]
Bytecode_Report :: struct {
    num_calls_inlined: s64;
    num_calls_total: s64;
    num_instructions_inlined: s64;
    num_instructions_total: s64;
}

// Workspace settings

// Whether a workspace counts as failed; see `compiler_set_workspace_status`.
// Sources: [@rubenbala/uppies, build.jai:374], [@corruptmemory/understanding-graphics-apis, first.jai:122], [@lainlayer/xchatger, first.jai:32]
Workspace_Status :: enum u32 {
    OK :: 0;
    FAILED :: 1;
}

// How `compiler_report` treats a problem. `ERROR` stops the code that reported it, `ERROR_CONTINUABLE` lets it go on while
// the build still fails, `WARNING` and `INFO` only print.
// Sources: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:01:47], [@valigo-2026-06-16-power-simplicity-jai, 0:24:18]
Report :: enum u32 {
    ERROR :: 0;
    ERROR_CONTINUABLE :: 1;
    WARNING :: 2;
    INFO :: 3;
}

// What `value` of `provide_import` is.
// Sources: [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:02:41], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:09:55], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:17:55]
Provided_Import_Type :: enum u32 {
    SHORT_NAME :: 0;
    PATH_TO_FILE :: 1;
    PATH_TO_DIRECTORY :: 2;
    FULL_TEXT :: 3;
}

// Why `get_root_type` did or did not find a type.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:14:22], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:25:43], [@jblow-stream-2022-07-11-bananas-resurrection, 1:45:13]
Get_Root_Type_Status :: enum u32 {
    UNINITIALIZED :: 0;
    SUCCESS :: 1;
    INPUT_IS_CODE_NULL :: 2;
    NO_ROOT :: 3;
    NOT_TYPED :: 4;
}

// What to leave out of the `TYPECHECKED` messages, and which reports to send. Pass it to `compiler_begin_intercept`.
// Sources: [@jblow-stream-2021-03-25-shipping-bugsnax-may-be-involved, 0:59:22], [@irvingwash/mechjet, build.jai:154], [@mariuzm/jai-lsp-scratch, server/build.jai:79]
Intercept_Flags :: enum_flags u32 {
    // Keep only declarations, headers, bodies and structs that have a note.
    SKIP_EXPRESSIONS_WITHOUT_NOTES :: 0x1;
    SKIP_DECLARATIONS :: 0x2;
    SKIP_PROCEDURE_HEADERS :: 0x4;
    SKIP_PROCEDURE_BODIES :: 0x8;
    SKIP_STRUCTS :: 0x10;
    SKIP_OTHERS :: 0x20;
    // Every `SKIP_` flag.
    SKIP_ALL :: 0x3f;
    // Fill `Polymorph_Report.records` and `Run_Directive_Report.records`.
    DO_PERFORMANCE_REPORT_POLYMORPHS :: 0x1000;
    DO_PERFORMANCE_REPORT_RUNS :: 0x2000;
}

// What `compiler_set_type_info_flags` changes about a struct's `Type_Info`.
// Sources: [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 1:15:22], [@acoto87/jai-modules, meta/module.jai:163]
Type_Info_Flags :: enum_flags u32 {
    // Leave the members out.
    NO_TYPE_INFO :: 0x1;
    // Describe procedure members as `*void`.
    PROCEDURES_ARE_VOID_POINTERS :: 0x2;
}

// The compiler's version, as `compiler_get_version_info` reports it.
// Sources: [@petengine/petengine, build/build.jai:309], [@stuart-mouse/jai-data-packer, module.jai:533], [@acoto87/jai-modules, meta/module.jai:162]
Version_Info :: struct {
    major: s32;
    minor: s32;
    micro: s32;
}

// A preset of settings for `set_optimization`.
// Sources: [@corruptmemory/jai-wayland, first.jai:257], [@orangelightning219/jai-format, first.jai:61], [@rubenbala/uppies, build.jai:102]
Optimization_Type :: enum u32 {
    DEBUG :: 0;
    VERY_DEBUG :: 1;
    OPTIMIZED :: 2;
    VERY_OPTIMIZED :: 3;
    OPTIMIZED_SMALL :: 4;
    OPTIMIZED_VERY_SMALL :: 5;
}

// Data segments

// A named piece of the program's data that a metaprogram asked for with `add_data_segment`. Only the compiler looks inside.
// Sources: [@bhattaraiashish/pixl, modules/Raddbg/module.jai:184], [@dirthutgames/emberborn-voxel, modules/raddbg_markup/module.jai:184], [@charlesastaylor/jai-raddebugger, module.jai:183]
Data_Segment :: struct {}

// Where `add_global_data` puts bytes.
// Sources: [@qiekn/jai, compiler/add_data_segment.jai:77], [@ivo-balbaert/the_way_to_jai, examples/30/30.15_global_data.jai:13], [@contextfreecode/jai-comparisons, multi.jai:30]
Data_Segment_Index :: enum u16 {
    // Read-write data.
    WRITABLE :: 0;
    // Read-write data that is not reset when the program restarts. Not supported.
    WRITABLE_NO_RESET :: 1;
    READ_ONLY :: 2;
    // Zero-filled data; the bytes given must be zero.
    BSS :: 3;
    // The segment passed as `user_segment`.
    USER_SEGMENT :: 0x10;
}

// How a global data segment may be used. The values combine: `READ`, `WRITE`, `EXECUTE`, and
// `ZEROED` for a segment whose bytes are all zero.
// Sources: [@qiekn/jai, compiler/add_data_segment.jai:68]
Data_Segment_Characteristics :: enum_flags u32 {
    READ :: 0x1;
    WRITE :: 0x2;
    EXECUTE :: 0x4;
    // The bytes are zero.
    ZEROED :: 0x8;
}

// One block of the program's global data.
// Sources: [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:02:02], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 1:09:42], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:17:18]
Global_Data_Segment_Info :: struct {
    segment_tag: Data_Segment_Kind;
    data: [] u8;
}

// The global data of a program: a version stamp and the description of each data segment.
// Sources: [@valigo-2024-12-28-metaprogramming-jai-implementing-odins-return-as, 2:01:57], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:18:39], [@jblow-stream-2023-09-12-super-morning-o-bros, 0:37:04]
Global_Data_Info :: struct {
    version_stamp: u64;
    segment_info: [] Global_Data_Segment_Info;
}

// The type table and the global data of a program. The compiler writes this in a fixed order: `type_table`, then
// `global_data_info`.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 4:05:25], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:19:51]
Runtime_Info :: struct {
    type_table: [] *Type_Info;
    global_data_info: *Global_Data_Info;
}

// Build options

// Every setting of a build. Get a copy with `get_build_options`, change it and give it back with `set_build_options`.
//
// The settings under `Commonly_Propagated` are the ones `copy_commonly_propagated_fields` copies from one options value to
// another.
// Sources: [@jblow-stream-2021-04-17-do-things-document-ship, 0:19:52], [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:17], [@unofficial-abner-coimbre-2019-01-11-4-jai-wednesday-tagging-your-code, 0:10:52]
Build_Options :: struct {
    output_type: Output_Type = .EXECUTABLE;
    output_executable_name: string;
    output_path: string;
    intermediate_path: string;
    entry_point_name: string = "main";
    append_executable_filename_extension := true;
    // Errors name a file by its short name, without the folders it is in.
    shorten_filenames_in_error_messages := false;

    // A pointer-sized number a metaprogram can keep with its options; the compiler does not read it.
    user_data_u64: u64;
    // Text a metaprogram can keep with its options; the compiler does not read it.
    user_data_string: string;
    // Bytes for the machine settings of the target CPU. See `get_machine_options_x86` in the Machine_X64 module.
    machine_options: [MACHINE_OPTIONS_SIZE] u8;

    temporary_storage_size: s32 = 32768;
    runtime_support_definitions: enum u8 {
        AUTO :: 0;
        ENTRY_POINT_AND_INIT :: 1;
        ONLY_INIT :: 2;
        OMIT :: 3;
    };
    runtime_storageless_type_info := false;
    lazy_foreign_function_lookups := false;
    prevent_compile_time_calls_from_runtime := false;
    write_added_strings := false;
    interactive_bytecode_debugger := false;
    enable_bytecode_inliner := true;
    // Merges identical compile-time procedures. jaic reads it and does not need it, so either value builds the same program.
    enable_bytecode_deduplication := true;
    // `RELEASE` when the LLVM stage optimizes, `DEBUG` when it does not. Changing it changes the LLVM settings to match, unless the same record also changes them; `set_optimization_level` picks exact settings.
    optimization_level: enum u32 {
        DEBUG :: 0;
        RELEASE :: 1;
    };

    // The arguments of the command line after the `-` that ends the compiler's own arguments.
    compile_time_command_line: [] string;
    additional_linker_arguments: [] string;
    use_custom_link_command := false;
    disable_redzone := false;
    enable_frame_pointers := true;

    // The code generator that writes the program. `llvm_options` configure `.LLVM` only.
    backend: Backend = .DEFAULT;
    llvm_options: LLVM_Options;
    x64_options: X64_Options;

    // A system version, such as 12.0: `Build_Options.Os_Version.{12, 0}`.
    Os_Version :: struct {
        major: s32;
        minor: s32;
    }

    using Commonly_Propagated: struct {
        os_target: Operating_System_Tag = OS;
        cpu_target: CPU_Tag = CPU;
        // The oldest system version the program runs on (macOS and iOS).
        minimum_os_version: Os_Version;
        context_size_max: s32 = 4096;

        array_bounds_check: enum u8 {
            OFF :: 0;
            ON :: 1;
            ALWAYS :: 2;
        } = .ON;
        cast_bounds_check: enum u8 {
            OFF :: 0;
            NONFATAL :: 1;
            FATAL :: 2;
        } = .FATAL;
        arithmetic_overflow_check: enum u8 {
            OFF :: 0;
            NONFATAL :: 1;
            FATAL :: 2;
        } = .OFF;
        null_pointer_check: enum u8 {
            OFF :: 0;
            ON :: 1;
        } = .ON;
        dead_code_elimination: enum u8 {
            NONE :: 0;
            ALL :: 1;
            MODULES_ONLY :: 2;
        } = .MODULES_ONLY;
        emit_debug_info: enum u8 {
            NONE :: 0;
            DWARF :: 1;
            CODEVIEW :: 2;
            DEFAULT :: 3;
        } = .DEFAULT;
        stack_trace := true;
        backtrace_on_crash: enum u8 {
            OFF :: 0;
            ON :: 1;
        } = .ON;

        text_output_flags: Text_Output_Flags = .OUTPUT_LINK_LINE | .OUTPUT_TIMING_INFO;
        use_ansi_color := true;
        use_visual_studio_message_format := false;
        use_natvis_compatible_types := false;
        debug_for_expansions := false;

        // The folders `#import` searches for modules.
        import_path: [..] string;
    }

    // Folders added to `import_path` when the options are set. It reads as empty: `import_path` lists every folder.
    modules_search_path_array: [..] string;

    Backend :: enum u32 {
        LLVM :: 0;
        // jaic's own code generator, for every CPU it writes. LLVM writes what it cannot.
        X64 :: 1;
        // `.LLVM` for an optimized program and `.X64` for any other, unless the command line says.
        DEFAULT :: 2;
    }

    // What a build produces: nothing, an executable, a dynamic library, a static library or an object
    // file.
    Output_Type :: enum u32 {
        NO_OUTPUT :: 0;
        EXECUTABLE :: 1;
        DYNAMIC_LIBRARY :: 2;
        STATIC_LIBRARY :: 3;
        OBJECT_FILE :: 4;
    }

    Text_Output_Flags :: enum_flags u32 {
        OUTPUT_LINK_LINE :: 0x1;
        OUTPUT_TIMING_INFO :: 0x2;
    }
}

// The older name of `Build_Options.Output_Type`.
// Sources: [@kevinw/jai-shooter, first.jai:26], [@nafonso/netrix, build.jai:14]
Build_Output_Type :: Build_Options.Output_Type #deprecated;

// Settings of the LLVM backend, found at `Build_Options.llvm_options`.
// Sources: [@jblow-stream-2023-06-09-compilerrrrrr, 1:12:19], [@ivo-balbaert/the_way_to_jai, examples/30/30.10_generate_llvm_bitcode.jai:14], [@eugnee/jai-import-linker-maybe-bug, first.jai:31]
LLVM_Options :: struct {
    bitcode_optimization_setting: Llvm_Bitcode_Optimization_Setting;
    machine_code_optimization_setting: Llvm_Machine_Code_Optimization_Setting;

    enable_tail_calls := false;
    enable_loop_unrolling := false;
    enable_slp_vectorization := false;
    enable_loop_vectorization := false;
    preserve_debug_info := true;
    merge_functions := false;
    disable_inlining := true;
    disable_mem2reg := false;
    enable_split_modules := true;
    function_sections := false;

    output_bitcode := false;
    output_llvm_ir := false;
    output_bitcode_before_optimizations := false;
    output_llvm_ir_before_optimizations := false;

    target_system_triple: string;
    target_system_cpu: string;
    target_system_features: string;
    // Raw LLVM options. Not supported: leave it empty.
    command_line: [] string;
}

// How much the LLVM bitcode stage optimizes. `UNSET` keeps the default, `O0` to `O3` are the
// numbered levels, `OS` favours small code and `OZ` the smallest code.
// Sources: [@de-senk/msf_gif, module.jai:20]
Llvm_Bitcode_Optimization_Setting :: enum u32 {
    UNSET :: 0;
    O0 :: 1;
    O1 :: 2;
    O2 :: 3;
    O3 :: 4;
    OS :: 5;
    OZ :: 6;
}

// How much machine code generation optimizes, from `NONE` to `AGGRESSIVE`. `UNSET` keeps the
// default.
// Sources: [@de-senk/msf_gif, module.jai:21]
Llvm_Machine_Code_Optimization_Setting :: enum u32 {
    UNSET :: 0;
    NONE :: 1;
    LESS :: 2;
    DEFAULT :: 3;
    AGGRESSIVE :: 4;
}

// Options that apply to x64 targets only. `enable_unix_runtime_frame_information` makes the
// generated code carry the frame information that unwinding needs on Unix targets.
// Sources: [@acoto87/jai-modules, meta/module.jai:89]
X64_Options :: struct {
    enable_unix_runtime_frame_information := false;
}

// The options `set_build_options_dc` can change while a build runs. Every field is applied, so the defaults are those of the workspace's own options:
// output is written and the executable gets its platform extension unless the call says otherwise.
// Sources: [@jblow-stream-2021-11-21-changing-laws-universe, 3:47:17], [@corruptmemory/jai-wayland, first.jai:39], [@rluba/uniform, first.jai:26]
Build_Options_During_Compile :: struct {
    write_added_strings: bool;
    append_executable_filename_extension := true;
    interactive_bytecode_debugger: bool;
    // Set to change the output name or folder; an empty string keeps the current one.
    output_executable_name: string;
    output_path: string;
    // Added to `additional_linker_arguments`.
    append_linker_arguments: [] string;
    do_output := true;
}

// Plugins

// A piece of a metaprogram that watches a build. The default metaprogram creates the plugins named by `+Name` arguments,
// calls their hooks and passes them every message. A plugin type starts with `using base: Metaprogram_Plugin`.
// Sources: [@jblow-stream-2023-06-28-programming-language-user-q, 1:14:24], [@jblow-stream-2025-07-14-compiler-game-programming, 1:22:41], [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 2:08:11]
Metaprogram_Plugin :: struct {
    // The workspace the plugin watches.
    workspace: Workspace;

    // Reads the plugin's options. Return false to stop the build.
    init: (plugin: *Metaprogram_Plugin, options: [] string) -> bool;
    // Reads the option at `cursor` in `options` and returns the position after the options it took. Returning `cursor`
    // means the option is not the plugin's. A plugin without `init` can set this instead.
    handle_one_option: (plugin: *Metaprogram_Plugin, options: [] string, cursor: s64) -> s64;
    // Runs before `compiler_begin_intercept`; it may change the intercept flags.
    before_intercept: (plugin: *Metaprogram_Plugin, flags: *Intercept_Flags);
    // Runs after interception has begun, to add source text.
    add_source: (plugin: *Metaprogram_Plugin);
    message: (plugin: *Metaprogram_Plugin, message: *Message);
    // Runs after the last message.
    finish: (plugin: *Metaprogram_Plugin);
    shutdown: (plugin: *Metaprogram_Plugin);
    // Prints what the plugin's options are.
    log_help: (plugin: *Metaprogram_Plugin);
    // Sets a named value from outside the build, such as a project name. Returns false for a key it does not know.
    communication_proc: (plugin: *Metaprogram_Plugin, key: string, value: string) -> bool;
}

// The syntax tree

// The operator of a `Code_Unary_Operator` or `Code_Binary_Operator`. A one-character operator is its character code
// (`cast(s32) #char "+"`); the longer ones are named here.
// Sources: [@kevinw/peel, src/ui/persist_controls.jai:252], [@kevinw/jai-gpu, ir_pipeline/ir_lowering.jai:1176], [@acoto87/jai-modules, meta/module.jai:157]
Operator_Type :: enum u32 {
    IS_EQUAL :: 131;
    IS_NOT_EQUAL :: 132;
    LOGICAL_AND :: 133;
    LOGICAL_OR :: 134;
    LESS_OR_EQUAL :: 135;
    GREATER_OR_EQUAL :: 136;
    SHIFT_LEFT :: 137;
    SHIFT_RIGHT :: 138;
    ROTATE_LEFT :: 139;
    ROTATE_RIGHT :: 140;
    PLUS_ASSIGN :: 145;
    MINUS_ASSIGN :: 146;
    TIMES_ASSIGN :: 147;
    DIV_ASSIGN :: 148;
    MOD_ASSIGN :: 149;
    SHIFT_LEFT_ASSIGN :: 150;
    SHIFT_RIGHT_ASSIGN :: 151;
    ROTATE_LEFT_ASSIGN :: 152;
    ROTATE_RIGHT_ASSIGN :: 153;
    BITWISE_AND_ASSIGN :: 154;
    BITWISE_OR_ASSIGN :: 155;
    BITWISE_XOR_ASSIGN :: 156;
    LOGICAL_AND_ASSIGN :: 157;
    LOGICAL_OR_ASSIGN :: 158;
    PREFIX_DEREFERENCE :: 168;
    // The older name of `PREFIX_DEREFERENCE`.
    POINTER_DEREFERENCE :: 168;
    POSTFIX_DEREFERENCE :: 169;
    ARRAY_SUBSCRIPT :: 500;
}

// The first part of every syntax node. Cast a `*Code_Node` to the struct that `kind` names.
// Sources: [@orangelightning219/jai-format, tests/tests.jai:82], [@evocn/graphics, modules/ctags/module.jai:66], [@rluba/stubborn, run.jai:115]
Code_Node :: struct {
    kind: Kind;
    // Where the node was read from: the file, and where it starts (`l0`, `c0`) and ends (`l1`, `c1`), counted from 1. A
    // node's `l0` is also `location.l0`.
    using location: Location;
    // A number that identifies the node among the nodes of one message.
    serial: s64;
    // The type of the node's value, when it has been type checked.
    type: *Type_Info;
    node_flags: Node_Flags;

    // A place in the source.
    Location :: struct {
        enclosing_load: *Message_File;
        l0: s32;
        c0: s32;
        l1: s32;
        c1: s32;
    }

    Node_Flags :: enum_flags u32 {
        // The argument was written `..value`.
        EXPRESSION_IS_SPREAD :: 0x1;
        NO_ARRAY_BOUNDS_CHECK :: 0x2;
        ALLOWED_BY_CONTEXT :: 0x4;
        STATEMENT_IS_DEFERRED :: 0x8;
        // The expression was written inside parentheses.
        IS_PARENTHESIZED :: 0x10;
        // The compiler made the node while rewriting the code. jaic reports the code as written, so it never sets this.
        // No public code shows its value.
        CREATED_BY_DESUGARING :: 0x20;
    }

    // The values here are the ones the compiler uses; a kind is named like its struct (`BLOCK` is `Code_Block`).
    Kind :: enum u32 {
        UNINITIALIZED :: 0;
        BLOCK :: 1;
        LITERAL :: 2;
        IDENT :: 3;
        UNARY_OPERATOR :: 4;
        BINARY_OPERATOR :: 5;
        PROCEDURE_BODY :: 6;
        PROCEDURE_CALL :: 7;
        CONTEXT :: 8;
        WHILE :: 9;
        IF :: 10;
        LOOP_CONTROL :: 11;
        CASE :: 12;
        EXPRESSION_QUERY :: 13;
        RETURN :: 14;
        FOR :: 15;
        EXTRACT :: 16;
        TYPE_INSTANTIATION :: 17;
        ENUM :: 18;
        PROCEDURE_HEADER :: 19;
        STRUCT :: 20;
        COMMA_SEPARATED_ARGUMENTS :: 21;
        MAKE_VARARGS :: 22;
        DIRECTIVE_BYTES :: 23;
        TYPE_QUERY :: 24;
        DECLARATION :: 25;
        CAST :: 26;
        DIRECTIVE_IMPORT :: 27;
        DIRECTIVE_THIS :: 28;
        DIRECTIVE_THROUGH :: 29;
        DIRECTIVE_LOAD :: 30;
        DIRECTIVE_RUN :: 31;
        DIRECTIVE_CODE :: 32;
        TYPE_DEFINITION :: 33;
        ASM :: 34;
        DIRECTIVE_BAKE :: 35;
        DIRECTIVE_MODIFY :: 36;
        RESOLVED_OVERLOAD :: 37;
        DIRECTIVE_CONTEXT_TYPE :: 38;
        PUSH_CONTEXT :: 39;
        NOTE :: 40;
        DIRECTIVE_PLACE :: 41;
        DIRECTIVE_SET_SCOPE :: 42;
        // The older name of `DIRECTIVE_SET_SCOPE`.
        DIRECTIVE_SCOPE :: 42;
        DIRECTIVE_LIBRARY :: 43;
        DIRECTIVE_LOCATION :: 44;
        DIRECTIVE_MODULE_PARAMETERS :: 45;
        DIRECTIVE_ADD_CONTEXT :: 46;
        DIRECTIVE_COMPILE_TIME :: 47;
        COMPOUND_DECLARATION :: 48;
        DEFER :: 49;
        USING :: 50;
        PLACEHOLDER :: 51;
        DIRECTIVE_INSERT :: 52;
        DIRECTIVE_PROCEDURE_NAME :: 53;
        DIRECTIVE_WILDCARD :: 54;
        DIRECTIVE_EXISTS :: 55;
        DIRECTIVE_POKE_NAME :: 56;
        DIRECTIVE_OVERLAY :: 58;
        DIRECTIVE_GET_SCOPE :: 59;
        DIRECTIVE_BIND_SCOPE :: 60;
    }
}

// A name. A polymorphic variable (`$T`) is an identifier with `DEFINES_POLYMORPH_VARIABLE`.
// Sources: [@weirdbirds/jay_ecs, system.jai:199], [@dbechrd/jai-trivial, module.jai:295], [@jai-toolbox/rename, module.jai:55]
Code_Ident :: struct {
    using #as base: Code_Node = .{ kind = .IDENT };
    name: string;
    // The declaration the name refers to, when it is known.
    resolved_declaration: *Code_Declaration;
    // The `/Restriction` of a polymorphic variable.
    polymorph_restriction: *Code_Node;
    flags: Flags;

    Flags :: enum_flags u32 {
        DEFINES_POLYMORPH_VARIABLE :: 0x1;
        // The name after the `.` of `a.name`.
        IS_RHS_OF_DOT_DEREFERENCE :: 0x2;
        HAS_SCOPE_MODIFIER :: 0x40;
        // `$$name`.
        DEFINES_BAKED_POLYMORPH_VARIABLE :: 0x80;
        // `$T/interface`.
        HAS_INTERFACE_RESTRICTION :: 0x100;
    }
}

// `context`.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:142], [@gufnz/jaimodules-ast_utils, module.jai:28], [@acoto87/jai-modules, meta/module.jai:142]
Code_Context :: struct {
    using #as base: Code_Node = .{ kind = .CONTEXT };
}

// A number, string, boolean, array, struct or pointer written in the code. A number is in `_s64`, `_u64` or `_float64`
// (the same eight bytes); `value_flags` says which.
// Sources: [@jblow-stream-2022-03-10-twitch-partner-swag-unboxing, 1:27:31], [@wrapperup/mew, module.jai:74], [@ivo-balbaert/the_way_to_jai, examples/26/26.36_changing_ast.jai:19]
Code_Literal :: struct {
    using #as base: Code_Node = .{ kind = .LITERAL };
    value_type: Value_Type;
    value_flags: Value_Flags;

    using values: union {
        _u64: u64;
        _s64: s64;
        _float64: float64;
        _string: string;
        // The parts of an array, a struct or a pointer literal, according to `value_type`.
        array_literal_info: *Code_Array_Literal_Info;
        struct_literal_info: *Code_Struct_Literal_Info;
        pointer_literal_info: *Code_Pointer_Literal_Info;
    }

    Value_Type :: enum u32 {
        UNINITIALIZED :: 0;
        NUMBER :: 1;
        STRING :: 2;
        BOOLEAN :: 3;
        TYPE :: 4;
        PROCEDURE :: 5;
        ARRAY :: 6;
        STRUCT :: 7;
        POINTER :: 8;
    }

    Value_Flags :: enum_flags u32 {
        IS_A_NUMBER :: 0x1;
        HEX :: 0x2;
        FLOAT :: 0x4;
        BINARY :: 0x20;
        // The number was written with a minus sign; `_s64` holds the negated value.
        MINUS_SIGN :: 0x40;
        // A float written with enough digits that it should be a `float64` unless told otherwise.
        DEFAULTS_TO_FLOAT64 :: 0x100;
        // A float that a `float32` cannot hold.
        REQUIRES_FLOAT64 :: 0x200;
        // A string written with `#string`.
        HERE_STRING :: 0x80;
        SIGNIFICANT_DIGITS :: 0x400;
    }
}

// The members of `.[...]`.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:493], [@stuart-mouse/jai-code-format, utils.jai:220], [@ostef/vk-engine, Modules/Build_Utils/generate_api.jai:192]
Code_Array_Literal_Info :: struct {
    element_type: *Code_Type_Instantiation;
    array_members: [] *Code_Node;
    alignment: *Code_Node;
    array_literal_flags: Flags;

    Flags :: enum_flags u32 {
        // The element type was not written.
        WAS_UNTYPED :: 0x1;
    }
}

// The members of `.{...}`. A member written `name = value` is a binary `=` operator.
// Sources: [@gufnz/jai, otherModules/Dynamic_Callback/utils.jai:304], [@gufnz/jaimodules-jai_parser, examples/code_field_inventory.jai:10], [@pixelrifts/jai-shader-transpiler, glsl_backend.jai:377]
Code_Struct_Literal_Info :: struct {
    type_expression: *Code_Type_Instantiation;
    arguments: [] *Code_Node;
}

// The value of a pointer literal in the code. `pointer_literal_type` says which kind it is, and
// `data_pointer` holds the address of a `DATA_POINTER` literal.
// Sources: [@gufnz/jai, otherModules/Dynamic_Callback/utils.jai:348], [@gufnz/jaimodules-jai_parser, parser.jai:6095], [@ostef/vk-engine, Modules/Build_Utils/generate_api.jai:183]
Code_Pointer_Literal_Info :: struct {
    pointer_literal_type: Pointer_Literal_Type;
    data_pointer: *void;
    // The distance from the symbol the pointer names; 0 for `null`.
    offset_from_symbol: s64;

    Pointer_Literal_Type :: enum u32 {
        UNINITIALIZED :: 0;
        DATA_POINTER :: 1;
        // `null`.
        CONSTANT_VALUE :: 2;
    }
}

// A unary operator applied to `subexpression`. `operator_type` says which operator.
// Sources: [@joaobzrr/jot_core, modules/jaidown/scanner/try.jai:27], [@kevinw/peel, src/ui/persist_controls.jai:251], [@acoto87/jai-modules, meta/module.jai:138]
Code_Unary_Operator :: struct {
    using #as base: Code_Node = .{ kind = .UNARY_OPERATOR };
    operator_type: Operator_Type;
    subexpression: *Code_Node;
}

// A binary operator, an assignment, a member access (`.`) or an index (`ARRAY_SUBSCRIPT`). In `.name` with no value on the
// left, `left` is null.
// Sources: [@breush/lava-jai, modules/Sill/plugin.jai:133], [@joaobzrr/jot_core, modules/jaidown/scanner/try.jai:100], [@acoto87/jai-modules, meta/module.jai:139]
Code_Binary_Operator :: struct {
    using #as base: Code_Node = .{ kind = .BINARY_OPERATOR };
    operator_type: Operator_Type;
    left: *Code_Node;
    right: *Code_Node;
    flags: Flags;

    Flags :: enum_flags u32 {
        SHIFT_MARKED_AS_LOGICAL :: 0x1;
        SHIFT_MARKED_AS_SMALL :: 0x2;
    }
}

// One argument of a call or a return, with its name when it was written `name = value`.
// Sources: [@ivo-balbaert/the_way_to_jai, examples/26/26.23_get_variable_name.jai:8], [@cbouwense/xcom-clone, build.jai:21], [@cbouwense/terraria-clone, build.jai:21]
Code_Argument :: struct {
    using #as base: Code_Node;
    expression: *Code_Node;
    name: *Code_Ident;
}

// A procedure call. `procedure_expression` is what is called, `arguments_unsorted` and
// `arguments_sorted` are the arguments, and `resolved_procedure_expression` is the procedure the
// call resolved to.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:126], [@ivo-balbaert/the_way_to_jai, examples/26/26.23_get_variable_name.jai:6], [@sjorsdonkers/yield-jai, src/yield.jai:290]
Code_Procedure_Call :: struct {
    using #as base: Code_Node = .{ kind = .PROCEDURE_CALL };
    procedure_expression: *Code_Node;
    // The arguments in the order they were written.
    arguments_unsorted: [] Code_Argument;
    // One value per parameter of the procedure, in its order: an omitted argument is the parameter's default, and
    // the values for a variadic parameter are one [Code_Make_Varargs]. The defaults and that node are not written
    // at the call, so neither is in a message's `all` or in a declaration's `subexpressions`.
    arguments_sorted: [] *Code_Node;
    resolved_procedure_expression: *Code_Node;
    // For a call of a name that has several overloads: the headers of every candidate. Null for
    // any other call.
    overloads: *[] *Code_Node;
    // For a call of a `#expand` macro: a block holding one declaration per argument, then the
    // statements of the macro's body. Null for any other call, and for a call inside the block to a macro that is already
    // being expanded.
    macro_expansion_block: *Code_Block;
    // What `push_context` or `,,` changes in the context for the call; null when nothing is changed.
    context_modification: *Context_Modification;
    flags: Flags;

    Context_Modification :: struct {
        modification_expressions: [] *Code_Node;
    }

    Flags :: enum_flags u32 {
        // `inline f()`.
        INLINE_YES :: 0x1;
        // `no_inline f()`.
        INLINE_NO :: 0x2;
        // Set on a node before inserting its code: the expression is the procedure the call resolves to,
        // as with `#procedure_of_call`, and nothing is called.
        RETURNS_PROCEDURE_POINTER_ONLY :: 0x10;
        NO_DEBUG :: 0x100;
        IS_MODULE_PARAMETERS :: 0x200;
    }
}

// A cast of `expression` to `target_type`. `cast_flags` say how it was written.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:250], [@joaobzrr/jot_core, modules/jaidown/scanner/try.jai:29], [@acoto87/jai-modules, meta/module.jai:134]
Code_Cast :: struct {
    using #as base: Code_Node = .{ kind = .CAST };
    target_type: *Code_Type_Instantiation;
    expression: *Code_Node;
    cast_flags: Cast_Flags;

    Cast_Flags :: enum_flags u32 {
        // `xx`.
        IS_IMPLICIT :: 0x1;
        IS_AUTO :: 0x4;
        NO_BOUNDS_CHECK :: 0x8;
        TRUNCATE :: 0x10;
        FORCE :: 0x80;
        VERY_FORCE :: 0x100;
        // `cast(T, x)`.
        HAS_FUNCTION_SYNTAX :: 0x800;
        // `x.(T)`.
        HAS_POSTFIX_SYNTAX :: 0x1000;
    }
}

// Statements between braces. `members` are the declarations among them.
// Sources: [@evocn/graphics, modules/ctags/module.jai:65], [@jai-toolbox/find_definition, module.jai:177], [@jai-toolbox/rename, module.jai:35]
Code_Block :: struct {
    using #as base: Code_Node = .{ kind = .BLOCK };
    block_type: Block_Type;
    block_flags: Block_Flags;
    members: [] *Code_Scope_Entry;
    statements: [] *Code_Node;
    // The struct whose body this block is; null for any other block.
    belongs_to_struct: *Code_Struct;
    // The block around this one; null for the outermost block of what was read.
    parent: *Code_Block;
    // The node whose body this block is: an `if` for its branches, a `case`, a loop, a procedure
    // body; null for a block that stands among other statements.
    owning_statement: *Code_Node;

    Block_Type :: enum u32 {
        UNINITIALIZED :: 0;
        // The statements of a procedure body or a nested block.
        IMPERATIVE :: 1;
        // The declarations of a struct, enum or module body.
        DATA_DECLARATIONS :: 2;
        ARGUMENTS :: 3;
        RETURNS :: 4;
        // The parameters of a polymorphic struct.
        STRUCT_ARGUMENTS :: 5;
        CONSTANTS :: 6;
    }

    Block_Flags :: enum_flags u32 {
        NO_ARRAY_BOUNDS_CHECK :: 0x1;
        NO_ARITHMETIC_OVERFLOW_CHECK :: 0x2;
    }
}

// An `if`, an `ifx`, a `#if` or a `switch` (an `if` with `IS_SWITCH_STATEMENT` whose `then_block` holds `Code_Case`s).
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:150], [@gufnz/jaimodules-ast_utils, module.jai:32], [@jai-toolbox/rename, module.jai:96]
Code_If :: struct {
    using #as base: Code_Node = .{ kind = .IF };
    condition: *Code_Node;
    then_block: *Code_Block;
    else_block: *Code_Block;
    if_flags: If_Flags;
    static_if_flags: Static_If_Flags;
    // For a `#if` switch, the case that was chosen.
    static_if_accepted_case: *Code_Case;

    If_Flags :: enum_flags u32 {
        IS_SWITCH_STATEMENT :: 0x1;
        IS_IFX :: 0x2;
        IS_STATIC :: 0x4;
        MARKED_AS_COMPLETE :: 0x8;
    }

    Static_If_Flags :: enum_flags u32 {
        // The `#if` condition was true.
        EVALUATED_AS_TRUE :: 0x1;
    }
}

// A `case` of a switch; `condition` is null for the default case.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:160], [@gufnz/jaimodules-ast_utils, module.jai:36], [@acoto87/jai-modules, meta/module.jai:137]
Code_Case :: struct {
    using #as base: Code_Node = .{ kind = .CASE };
    condition: *Code_Node;
    then_block: *Code_Block;
    marked_as_fallthrough: bool;
}

// A `while` loop that runs `block` as long as `condition` holds.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:145], [@gufnz/jaimodules-ast_utils, module.jai:30], [@jai-toolbox/rename, module.jai:100]
Code_While :: struct {
    using #as base: Code_Node = .{ kind = .WHILE };
    condition: *Code_Node;
    block: *Code_Block;
}

// A `for` loop. `iteration_expression_right` is the end of a range (`a..b`).
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:174], [@gufnz/jaimodules-ast_utils, module.jai:42], [@jai-toolbox/rename, module.jai:103]
Code_For :: struct {
    using #as base: Code_Node = .{ kind = .FOR };
    iteration_expression: *Code_Node;
    iteration_expression_right: *Code_Node;
    ident_it: *Code_Ident;
    ident_it_index: *Code_Ident;
    // The declarations of `it` and `it_index`, flagged `IS_ITERATOR`.
    ident_decl: *Code_Declaration;
    index_decl: *Code_Declaration;
    want_pointer_expression: *Code_Node;
    want_reverse_expression: *Code_Node;
    block: *Code_Block;
    for_flags: For_Flags;
    macro_expansion_procedure_call: *Code_Procedure_Call;
    want_replacement_for_expansion: *Code_Node;

    For_Flags :: enum_flags u32 {
        POINTER :: 0x1;
        REVERSE :: 0x2;
    }
}

// `break`, `continue` or `remove`, with the loop it names.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:156], [@gufnz/jaimodules-ast_utils, module.jai:34], [@acoto87/jai-modules, meta/module.jai:147]
Code_Loop_Control :: struct {
    using #as base: Code_Node = .{ kind = .LOOP_CONTROL };
    control_type: Control_Type;
    target_ident: *Code_Ident;

    Control_Type :: enum u32 {
        BREAK :: 0;
        CONTINUE :: 1;
        REMOVE :: 2;
    }
}

// A `return`. `arguments_unsorted` are the values as written and `arguments_sorted` the same values
// in the order of the procedure's results.
// Sources: [@cbouwense/xcom-clone, build.jai:17], [@cbouwense/terraria-clone, build.jai:17], [@acoto87/jai-modules, meta/module.jai:105]
Code_Return :: struct {
    using #as base: Code_Node = .{ kind = .RETURN };
    arguments_unsorted: [] Code_Argument;
    arguments_sorted: [] *Code_Node;
    return_flags: Return_Flags;

    Return_Flags :: enum_flags u32 {
        IS_BACKTICKED :: 0x1;
        // The `return` a quick lambda's body gets.
        AUTO_INSERTED_FOR_QUICK_LAMBDA :: 0x2;
        // Written `return,macro_constant`: the macro's result is a compile-time constant.
        MACRO_CONSTANT :: 0x4;
    }
}

// A `defer` of `block`. `is_backticked` is set when it was written with a backtick.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:336], [@gufnz/jaimodules-ast_utils, module.jai:120], [@acoto87/jai-modules, meta/module.jai:125]
Code_Defer :: struct {
    using #as base: Code_Node = .{ kind = .DEFER };
    block: *Code_Block;
    is_backticked: bool;
}

// `using` of an expression, or the `using` of a parameter. A filter is `only(...)`, `except(...)` or `map(...)`.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:340], [@gufnz/jaimodules-ast_utils, module.jai:122], [@acoto87/jai-modules, meta/module.jai:124]
Code_Using :: struct {
    using #as base: Code_Node = .{ kind = .USING };
    expression: *Code_Node;
    filter_type: Filter_Type;
    filter_expression: *Code_Node;
    no_parameters: bool;

    Filter_Type :: enum u32 {
        NONE :: 0;
        ONLY :: 1;
        EXCEPT :: 2;
        MAP :: 3;
    }
}

// A `push_context` statement: `block` runs with `to_push` as the context.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:298], [@gufnz/jaimodules-ast_utils, module.jai:97], [@acoto87/jai-modules, meta/module.jai:143]
Code_Push_Context :: struct {
    using #as base: Code_Node = .{ kind = .PUSH_CONTEXT };
    to_push: *Code_Node;
    block: *Code_Block;
    push_context_flags: Flags;

    Flags :: enum_flags u32 {
        IS_BACKTICKED :: 0x1;
        // A `push_context` with no block that lasts to the end of the scope.
        DEFER_POP :: 0x2;
    }
}

// A name declaration or an `a: T = value` declaration, as a variable, a constant or a parameter.
// Sources: [@evocn/graphics, modules/ctags/module.jai:67], [@weirdbirds/jay_ecs, system.jai:206], [@ntaulbut/npp_jai_completion, module.jai:94]
Code_Declaration :: struct {
    using #as entry: Code_Scope_Entry = .{ kind = .DECLARATION };
    type_inst: *Code_Type_Instantiation;
    expression: *Code_Node;
    flags: Flags;
    notes: [] *Code_Note;
    alignment_expression: *Code_Node;

    Flags :: enum_flags u32 {
        IS_CONSTANT :: 0x1;
        IS_MARKED_AS_AS :: 0x2;
        IS_MARKED_AS_DISCARD :: 0x4;
        // The declaration of a `for` loop's `it` or `it_index`.
        IS_ITERATOR :: 0x8;
        // A member a struct got from `using`, not one written in its body.
        IS_IMPORTED :: 0x10;
        NO_RESET :: 0x40;
        IS_UNINITIALIZED :: 0x80;
        SCOPE_FILE :: 0x80000;
        IS_GLOBAL :: 0x100000;
        AUTO_VALUE_BAKE :: 0x4000;
        AUTO_VALUE_BAKE_IS_REQUIRED :: 0x8000;
        PROGRAM_EXPORT :: 0x20000;
        ELSEWHERE :: 0x40000;
        HAS_SCOPE_MODIFIER :: 0x200000;
    }
}

// `a, b := f()`. The names are in `comma_separated_assignment`; the type, value and flags are in `declaration_properties`.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:329], [@gufnz/jaimodules-ast_utils, module.jai:118], [@acoto87/jai-modules, meta/module.jai:109]
Code_Compound_Declaration :: struct {
    using #as base: Code_Node = .{ kind = .COMPOUND_DECLARATION };
    comma_separated_assignment: *Code_Comma_Separated_Arguments;
    declaration_properties: *Code_Declaration;
    alignment_expression: *Code_Node;
    // The notes on the declaration, the same ones `declaration_properties` holds.
    notes: [] *Code_Note;
}

// A comma separated list, such as the left side of `a, b := f();`. Each item is a node with a
// modifier.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:226], [@gufnz/jaimodules-ast_utils, module.jai:56], [@acoto87/jai-modules, meta/module.jai:144]
Code_Comma_Separated_Arguments :: struct {
    using #as base: Code_Node = .{ kind = .COMMA_SEPARATED_ARGUMENTS };
    arguments: [] *Code_Comma_Separated_Argument;
}

// One item of a comma separated list: `node`, and a `modifier` that says whether this statement
// declares its name.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:507]
Code_Comma_Separated_Argument :: struct {
    node: *Code_Node;
    modifier: Modifier;

    Modifier :: enum u32 {
        NONE :: 0;
        // The name is declared by this statement.
        DECLARE :: 1;
        // The name is an existing variable that is assigned.
        ASSIGN :: 2;
    }
}

// A note attached to a declaration. `text` is the note's text.
// Sources: [@orangelightning219/jai-format, tests/tests.jai:172], [@irvingwash/mechjet, build.jai:259], [@rluba/stubborn, run.jai:186]
Code_Note :: struct {
    using #as base: Code_Node = .{ kind = .NOTE };
    text: string;
}

// A type written in the code: `*T`, `[N] T`, `[] T`, `[..] T`, `#type ...`, a procedure type or a name.
// Sources: [@breush/lava-jai, modules/Sill/plugin.jai:119], [@joaobzrr/jot_core, modules/jaidown/scanner/try.jai:104], [@acoto87/jai-modules, meta/module.jai:113]
Code_Type_Instantiation :: struct {
    using #as base: Code_Node = .{ kind = .TYPE_INSTANTIATION };
    // The type, when it could be worked out.
    result: *Type_Info;
    inst_flags: Inst_Flags;
    pointer_to: *Code_Type_Instantiation;
    array_element_type: *Code_Type_Instantiation;
    array_dimension: *Code_Node;
    type_directive_target: *Code_Type_Instantiation;
    type_valued_expression: *Code_Node;
    must_implement: *Code_Node;

    Inst_Flags :: enum_flags u32 {
        VARARGS :: 0x1;
        RESIZABLE :: 0x2;
        TYPE_OF_PROCEDURE :: 0x4;
        TYPE_DIRECTIVE :: 0x8;
        TYPE_DIRECTIVE_DISTINCT :: 0x10;
        TYPE_DIRECTIVE_ISA :: 0x20;
        ARRAY_VIEW :: 0x40;
        INTERFACE :: 0x80;
    }
}

// A procedure's signature. `body_or_null` is null for a declaration without a body, and
// `constants_block` holds, for an instance of a polymorphic procedure, what it was made for.
// Sources: [@jblow-stream-2022-11-01-delivering-value-people, 0:07:15], [@jblow-stream-2021-09-16-value, 1:50:13], [@orangelightning219/jai-format, tests/tests.jai:83]
Code_Procedure_Header :: struct {
    using #as base: Code_Node = .{ kind = .PROCEDURE_HEADER };
    name: string;
    arguments: [] *Code_Declaration;
    parameter_usings: [] *Code_Using;
    returns: [] *Code_Declaration;
    constants_block: *Code_Block;
    foreign_function_name: string;
    library_identifier: *Code_Ident;
    modify_directives: [] *Code_Directive_Modify;
    deprecation_string: string;
    // For an instance of a polymorphic procedure: the header it was made from. Null otherwise.
    polymorph_source_header: *Code_Procedure_Header;
    body_or_null: *Code_Procedure_Body;
    procedure_flags: Procedure_Flags;
    notes: [] *Code_Note;
}

// The body of a procedure: its `header` and the `block` that runs.
// Sources: [@jblow-stream-2021-09-16-value, 1:50:18], [@evocn/graphics, modules/ctags/module.jai:65], [@jai-toolbox/rename, module.jai:266]
Code_Procedure_Body :: struct {
    using #as base: Code_Node = .{ kind = .PROCEDURE_BODY };
    header: *Code_Procedure_Header;
    block: *Code_Block;
    body_flags: Body_History;
}

// A struct. `block` holds the members, `arguments_block` the parameters of a polymorphic struct,
// `constants_block` its constants and `notes` the notes on it.
// Sources: [@evocn/graphics, modules/ctags/module.jai:208], [@weirdbirds/jay_ecs, system.jai:220], [@jai-toolbox/rename, module.jai:249]
Code_Struct :: struct {
    using #as base: Code_Node = .{ kind = .STRUCT };
    block: *Code_Block;
    // The parameters of a polymorphic struct.
    arguments_block: *Code_Block;
    constants_block: *Code_Block;
    modify_directives: [] *Code_Directive_Modify;
    notes: [] *Code_Note;
    alignment: s64;
    // The struct's type, when it has been created.
    defined_type: *Type_Info_Struct;
    textual_flags: Struct_Textual_Flags;
}

// An enum. `block` holds the members, `internal_type_inst` the type of its values, `notes` the
// notes on it, and `marked_as_complete` and `marked_as_specified` whether it was marked so.
// Sources: [@evocn/graphics, modules/ctags/module.jai:224], [@evocn/eon, modules/ctags/module.jai:224], [@rluba/jai-ctags, module.jai:224]
Code_Enum :: struct {
    using #as base: Code_Node = .{ kind = .ENUM };
    block: *Code_Block;
    internal_type_inst: *Code_Type_Instantiation;
    external_type: *Type_Info_Enum;
    notes: [] *Code_Note;
    marked_as_complete: bool;
    marked_as_specified: bool;
    is_flags: bool;
}

// Directives

// A `#run`: the `procedure` that runs at compile time. For `#assert`, `assertion_string` and
// `message` describe the check.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:268], [@gufnz/jaimodules-ast_utils, module.jai:80], [@acoto87/jai-modules, meta/module.jai:140]
Code_Directive_Run :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_RUN };
    // What runs: the expression, block or condition the source wrote, or a procedure that
    // runs with no arguments.
    procedure: *Code_Node;
    flags: Flags;
    // For `#assert`, the text of the condition and the message.
    assertion_string: string;
    message: *Code_Node;

    Flags :: enum_flags u32 {
        // The node is an `#assert`.
        ASSERTION :: 0x1;
        STALLABLE :: 0x2;
        // The compiler wrote the `#run`, not the program.
        SYNTACTICALLY_IMPLICIT :: 0x4;
        HAS_IMPLICIT_RETURN_TYPES :: 0x8;
    }
}

// A `#code` directive: `expression` is the code it quotes and `code_flags` say how it was written.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:272], [@gufnz/jaimodules-ast_utils, module.jai:82], [@acoto87/jai-modules, meta/module.jai:117]
Code_Directive_Code :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_CODE };
    expression: *Code_Node;
    code_flags: Flags;

    Flags :: enum_flags u32 {
        // `#code,null`.
        NULL :: 0x2;
        CALLER_CODE :: 0x4;
        TYPED :: 0x8;
    }
}

// An `#insert`: `expression` is the code to insert. `scope_redirection` is the scope it is inserted
// into, and the `_replacement` members are what stands in for `break`, `continue` and `remove`
// inside it. `is_internal` is set when the insert is written with the `internal` flag.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:348], [@gufnz/jaimodules-ast_utils, module.jai:127], [@sjorsdonkers/yield-jai, src/yield.jai:722]
Code_Directive_Insert :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_INSERT };
    expression: *Code_Node;
    // The code the insert stands for, when `expression` is a `#code` value written there or a
    // macro parameter whose code is known at the call. Null otherwise.
    expansion: *Code_Node;
    is_internal: bool;
    scope_redirection: *Code_Node;
    break_replacement: *Code_Node;
    continue_replacement: *Code_Node;
    remove_replacement: *Code_Node;
}

// An `#exists` query about `query_expression`, with an optional `sync_expression`.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:325], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:364], [@gufnz/jaimodules-ast_utils, module.jai:133]
Code_Directive_Exists :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_EXISTS };
    query_expression: *Code_Node;
    sync_expression: *Code_Node;
}

// A `#bake_arguments`, `#bake_constants` or `#dynamic_specialize` applied to `procedure_call`.
// `bake_type` says which.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:283], [@gufnz/jaimodules-ast_utils, module.jai:88], [@acoto87/jai-modules, meta/module.jai:153]
Code_Directive_Bake :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_BAKE };
    procedure_call: *Code_Procedure_Call;
    bake_type: Bake_Type;

    Bake_Type :: enum u32 {
        // `#bake_constants`.
        CONSTANTS_BAKE :: 0;
        // `#bake_arguments`.
        PARAMETER_VALUE_BAKE :: 1;
        // `#dynamic_specialize`.
        DYNAMIC_SPECIALIZE :: 2;
    }
}

// A `#bytes` directive whose bytes come from `expression`.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:322], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:234], [@gufnz/jaimodules-ast_utils, module.jai:60]
Code_Directive_Bytes :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_BYTES };
    expression: *Code_Node;
}

// `#location`, `#location(x)`, `#caller_location` or `#caller_code`.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:315], [@gufnz/jaimodules-ast_utils, module.jai:109], [@acoto87/jai-modules, meta/module.jai:119]
Code_Directive_Location :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_LOCATION };
    expression: *Code_Node;
    is_caller_location: bool;
    is_caller_code: bool;
}

// A `#procedure_name` directive. `argument` is its argument.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:335], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:357], [@gufnz/jaimodules-ast_utils, module.jai:129]
Code_Directive_Procedure_Name :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_PROCEDURE_NAME };
    argument: *Code_Node;
}

// An `#add_context` directive; `expression` is the declaration added to the context.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:320], [@stuart-mouse/jai-code-format, module.jai:625], [@gufnz/jaimodules-ast_utils, module.jai:113]
Code_Directive_Add_Context :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_ADD_CONTEXT };
    expression: *Code_Node;
}

// A `#modify` directive. `block` is the code that checks or changes the arguments of a polymorphic
// procedure.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:287], [@gufnz/jaimodules-ast_utils, module.jai:90], [@acoto87/jai-modules, meta/module.jai:150]
Code_Directive_Modify :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_MODIFY };
    block: *Code_Block;
}

// An `#overlay` directive that applies `declaration_or_using` to `target_expression`.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:333], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:377], [@gufnz/jaimodules-ast_utils, module.jai:140]
Code_Directive_Overlay :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_OVERLAY };
    target_expression: *Code_Node;
    declaration_or_using: *Code_Node;
}

// A scope directive such as `#scope_file`. `scope_type` says which.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:331], [@stuart-mouse/jai-code-format, module.jai:832]
Code_Directive_Set_Scope :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_SET_SCOPE };
    scope_type: Scope_Type;

    Scope_Type :: enum u32 {
        EXPORT :: 0;
        FILE :: 1;
        INTERNAL :: 2;
    }
}

// The older name of `Code_Directive_Set_Scope`.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:308], [@gufnz/jaimodules-ast_utils, module.jai:105], [@acoto87/jai-modules, meta/module.jai:151]
Code_Directive_Scope :: Code_Directive_Set_Scope;

// A scope value: `#scope_current`, `#scope_caller`, `#scope_ident(x)`, `#scope_parent(x)` or `#scope_make(parent)`.
// `get_scope_type` says which and `argument` holds the operand, which is null for `#scope_current` and `#scope_caller`.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:330], [@stuart-mouse/jai-code-format, module.jai:833]
Code_Directive_Get_Scope :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_GET_SCOPE };
    get_scope_type: Get_Scope_Type;
    argument: *Code_Node;
    // Filled in by the compiler, not part of the written code.
    result: *Code_Block;

    Get_Scope_Type :: enum u32 {
        CURRENT :: 0;
        IDENT :: 1;
        ARGUMENTS :: 2;
        RETURNS :: 3;
        CONSTANTS :: 4;
        BODY :: 5;
        PARENT :: 6;
        CALLER :: 7;
        MAKE :: 8;
        UNINITIALIZED :: 9;
    }
}

// `#scope_bind(scope_argument)(idents)`: makes the named local variables visible in the scope `scope_argument` gives.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:315], [@stuart-mouse/jai-code-format, module.jai:834]
Code_Directive_Bind_Scope :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_BIND_SCOPE };
    scope_argument: *Code_Node;
    idents: [] *Code_Ident;
}

// A `#through` directive.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:262], [@gufnz/jaimodules-ast_utils, module.jai:75], [@acoto87/jai-modules, meta/module.jai:115]
Code_Directive_Through :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_THROUGH };
}

// A `#load`. `short_name` is the file name as written and `fully_pathed_filename` the file it
// resolved to.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:329], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:265], [@gufnz/jaimodules-ast_utils, module.jai:77]
Code_Directive_Load :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_LOAD };
    short_name: string;
    fully_pathed_filename: string;
}

// `#import`. The parameters in the first parentheses are `module_parameters_call`, those after `#program` are
// `program_parameters_call`.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:255], [@gufnz/jaimodules-ast_utils, module.jai:71], [@acoto87/jai-modules, meta/module.jai:141]
Code_Directive_Import :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_IMPORT };
    name: string;
    module_parameters_call: *Code_Procedure_Call;
    program_parameters_call: *Code_Procedure_Call;
    // Whether `name` is a module, a file, a directory or the text itself (`#import,file`, `#import,dir`, `#import,string`).
    import_type: Provided_Import_Type;
    flags: Flags;

    Flags :: enum_flags u32 {
        UNSHARED :: 0x1;
    }
}

// A `#module_parameters` directive. `module_parameters`, `program_parameters` and `common_code` are
// the nodes it holds.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:319], [@gufnz/jaimodules-ast_utils, module.jai:111], [@acoto87/jai-modules, meta/module.jai:152]
Code_Directive_Module_Parameters :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_MODULE_PARAMETERS };
    module_parameters: *Code_Node;
    program_parameters: *Code_Node;
    common_code: *Code_Node;
}

// Inline assembly. The compiler keeps its parts as attributes (`Syntax_Key`), not as members.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:280], [@gufnz/jaimodules-ast_utils, module.jai:86], [@acoto87/jai-modules, meta/module.jai:126]
Code_Asm :: struct {
    using #as base: Code_Node = .{ kind = .ASM };
}

// Nodes the compiler does not produce yet. They are kept so that code written for them can cast and read them.

// A directive such as `#foo x` that the compiler does not know. Its name and argument are attributes.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:345], [@gufnz/jaimodules-ast_utils, module.jai:124], [@acoto87/jai-modules, meta/module.jai:155]
Code_Placeholder :: struct {
    using #as base: Code_Node = .{ kind = .PLACEHOLDER };
}

// A directive that names the type of the context.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:324], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:369], [@gufnz/jaimodules-ast_utils, module.jai:135]
Code_Directive_Context_Type :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_CONTEXT_TYPE };
}

// A `#library` directive that names the native library `name`.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:328], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:291], [@gufnz/jaimodules-ast_utils, module.jai:92]
Code_Directive_Library :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_LIBRARY };
    name: string;
    library_flags: Library_Flags;

    Library_Flags :: enum_flags u32 {
        // `#system_library`.
        IS_SYSTEM_LIBRARY :: 0x1;
        DYNAMIC_LIBRARY_UNAVAILABLE :: 0x2;
        STATIC_LIBRARY_UNAVAILABLE :: 0x4;
        LINK_ALWAYS :: 0x8;
    }
}

// A `#poke_name` directive that puts a name into the module `module_struct` names.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:276], [@gufnz/jaimodules-ast_utils, module.jai:84], [@acoto87/jai-modules, meta/module.jai:118]
Code_Directive_Poke_Name :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_POKE_NAME };
    module_struct: *Code_Node;
}

// A `#wildcard` directive. It has no members of its own.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:361], [@gufnz/jaimodules-ast_utils, module.jai:131], [@acoto87/jai-modules, meta/module.jai:121]
Code_Directive_Wildcard :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_WILDCARD };
}

// A query about the expression `expression_to_query`. `query_kind` says which.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:341], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:294], [@gufnz/jaimodules-ast_utils, module.jai:95]
Code_Expression_Query :: struct {
    using #as base: Code_Node = .{ kind = .EXPRESSION_QUERY };
    expression_to_query: *Code_Node;
    query_kind: Query_Kind;

    Query_Kind :: enum u32 {
        TYPE_OF :: 0;
        IS_CONSTANT :: 1;
        CODE_OF :: 2;
    }
}

// A query about the type `type_to_query`. `query_kind` says which.
// Sources: [@gufnz/jaimodules-jai_parser, parser.jai:356], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:311], [@gufnz/jaimodules-ast_utils, module.jai:107]
Code_Type_Query :: struct {
    using #as base: Code_Node = .{ kind = .TYPE_QUERY };
    type_to_query: *Code_Node;
    query_kind: Query_Kind;

    Query_Kind :: enum u32 {
        SIZE_OF :: 0;
        TYPE_INFO :: 1;
        INITIALIZER_OF :: 2;
    }
}

// An extraction of a value from `from`.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:230], [@gufnz/jaimodules-ast_utils, module.jai:58], [@acoto87/jai-modules, meta/module.jai:145]
Code_Extract :: struct {
    using #as base: Code_Node = .{ kind = .EXTRACT };
    from: *Code_Node;
}

// A variable argument list made from `expressions`, each of `element_type`.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:238], [@gufnz/jaimodules-ast_utils, module.jai:62], [@acoto87/jai-modules, meta/module.jai:146]
Code_Make_Varargs :: struct {
    using #as base: Code_Node = .{ kind = .MAKE_VARARGS };
    expressions: [] *Code_Node;
    element_type: *Type_Info;
}

// The overload a call resolved to: `result` stands in for `source_expression`.
// Sources: [@gufnz/jaimodules-jai_parser, examples/code_field_inventory.jai:11], [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:372], [@gufnz/jaimodules-ast_utils, module.jai:138]
Code_Resolved_Overload :: struct {
    using #as base: Code_Node = .{ kind = .RESOLVED_OVERLOAD };
    source_expression: *Code_Node;
    result: *Code_Node;
}

// A declaration's name: what `Code_Declaration` builds on, and what a block's `members` are viewed as.
// Sources: [@breush/lava-jai, modules/Sill/plugin.jai:182], [@sjorsdonkers/yield-jai, src/yield.jai:1075], [@acoto87/jai-modules, meta/module.jai:108]
Code_Scope_Entry :: struct {
    using #as base: Code_Node;
    name: string;
}

// A type definition. `type_expression` is the type it defines.
// Sources: [@electro593/just-an-idea, server/src/modules/Ast_Visitor.jai:188], [@gufnz/jaimodules-ast_utils, module.jai:45], [@acoto87/jai-modules, meta/module.jai:149]
Code_Type_Definition :: struct {
    using #as base: Code_Node = .{ kind = .TYPE_DEFINITION };
    type_expression: *Code_Node;
}
