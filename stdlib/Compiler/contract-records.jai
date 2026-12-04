// The records and enums of the compiler API: messages, build options, plugins, the syntax tree and the reports.
//
// The compiler fills these in by member name, so a member only has to exist with a type of the right kind (a number, a
// string, a pointer or an array view). Order and layout are free. `crates/jaic/src/records.rs` lists the record types the
// compiler produces; the enum values that Rust code also uses are checked against this file by
// `crates/jaic/tests/typed_builtin_keys.rs`.

// Messages

// What the compiler tells a metaprogram. `kind` says which of the `Message_*` records below it is.
// Sources: [@code-70, first.jai:293], [@code-140, build.jai:465], [@code-302, tests/tests.jai:67]
Message :: struct {
    kind: Kind;
    workspace: Workspace;

    Kind :: enum u32 {
        UNINITIALIZED :: 0;
        FILE :: 1;
        IMPORT :: 2;
        FAILED_IMPORT :: 3;
        PHASE :: 4;
        TYPECHECKED :: 5;
        COMPLETE :: 6;
        DEBUG_DUMP :: 7;
        ERROR :: 8;
        PERFORMANCE_REPORT :: 9;
    }
}

// A source file was loaded.
// Sources: [@code-168, build.jai:220], [@code-176, examples/30/30.5_compiler_intercept.jai:32], [@code-190, module.jai:47]
Message_File :: struct {
    using #as base: Message;
    fully_pathed_filename: string;
    // The import that brought the file in.
    enclosing_import: *Message_Import;
    // The text was added with `add_build_string`, not read from disk.
    from_a_string: bool;
}

// A module was imported.
// Sources: [@code-176, examples/30/30.5_compiler_intercept.jai:36], [@code-449, modules/unotest.jai:340], [@code-450, unotest.jai:383]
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
// Sources: [@code-121, client/modules/JAMM/plugin.jai:182], [@code-408, build.jai:50], [@code-288, build.jai:53]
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
// Sources: [@code-140, build.jai:468], [@code-302, tests/tests.jai:87], [@code-344, build.jai:125]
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
// Sources: [@code-302, tests/tests.jai:74], [@code-168, build.jai:237], [@code-339, run.jai:108]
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
// Sources: [@code-302, tests/tests.jai:77], [@code-168, build.jai:239], [@code-339, run.jai:110]
Typechecked :: struct(T: Type) {
    expression: *T;
    subexpressions: [] *Code_Node;
}

// The compiler's own text of a debug dump, sent when a `DEBUG_DUMP` message is requested.
// Sources: [@code-176, examples/30/30.5_compiler_intercept.jai:68], [@code-12, meta/module.jai:100], [@code-215, examples/30/30.5_compiler_intercept.jai:68]
Message_Debug_Dump :: struct {
    using #as base: Message;
    dump_text: string;
}

// The last message of a workspace.
// Sources: [@code-70, first.jai:295], [@code-344, build.jai:133], [@code-71, first.jai:207]
Message_Complete :: struct {
    using #as base: Message;
    error_code: enum u8 {
        NONE :: 0;
        COMPILATION_FAILED :: 1;
    };
}

// Timings and counts of a build, sent once per workspace when `Intercept_Flags` asks for the report.
Message_Performance_Report :: struct {
    using #as base: Message;
    time_report: *Time_Report;
    run_directive_report: *Run_Directive_Report;
    polymorph_report: *Polymorph_Report;
    bytecode_report: *Bytecode_Report;
}

// Seconds spent in each part of the build.
Time_Report :: struct {
    run_directives: float64;
    bytecode_inlining: float64;
    bytecode_generating: float64;
}

// The `#run` directives of a build. `records` is filled only when `reported` is set.
Run_Directive_Report :: struct {
    reported: bool;
    records: [] Record;
}

// The polymorphic procedures of a build. `records` is filled only when `reported` is set.
Polymorph_Report :: struct {
    num_solves_invoked: s64;
    num_solves_used: s64;
    reported: bool;
    records: [] Record;
}

// One entry of a `Run_Directive_Report` (`callee`, `num_stalls`, `elapsed_time`) or of a `Polymorph_Report` (the rest).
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
Distinct_Polymorph :: struct {
    polymorphed: *Code_Procedure_Header;
    location: *Source_Code_Location;
}

// Instruction counts of the generated bytecode.
Bytecode_Report :: struct {
    num_calls_inlined: s64;
    num_calls_total: s64;
    num_instructions_inlined: s64;
    num_instructions_total: s64;
}

// Workspace settings

// Whether a workspace counts as failed; see `compiler_set_workspace_status`.
// Sources: [@code-344, build.jai:374], [@code-71, first.jai:122], [@code-237, first.jai:32]
Workspace_Status :: enum u32 {
    OK :: 0;
    FAILED :: 1;
}

// How `compiler_report` treats a problem. `ERROR` stops the code that reported it, `ERROR_CONTINUABLE` lets it go on while
// the build still fails, `WARNING` and `INFO` only print.
// Sources: [@code-82, build.jai:206], [@code-233, module.jai:737], [@code-12, meta/module.jai:161]
Report :: enum u32 {
    ERROR :: 0;
    ERROR_CONTINUABLE :: 1;
    WARNING :: 2;
    INFO :: 3;
}

// What `value` of `provide_import` is.
Provided_Import_Type :: enum u32 {
    SHORT_NAME :: 0;
    PATH_TO_FILE :: 1;
    PATH_TO_DIRECTORY :: 2;
    FULL_TEXT :: 3;
}

// Why `get_root_type` did or did not find a type.
Get_Root_Type_Status :: enum u32 {
    UNINITIALIZED :: 0;
    SUCCESS :: 1;
    INPUT_IS_CODE_NULL :: 2;
    NO_ROOT :: 3;
    NOT_TYPED :: 4;
}

// What to leave out of the `TYPECHECKED` messages, and which reports to send. Pass it to `compiler_begin_intercept`.
// Sources: [@code-168, build.jai:154], [@code-371, build.jai:55], [@code-422, day1/first.jai:90]
Intercept_Flags :: enum_flags u32 {
    // Keep only declarations, headers, bodies and structs that have a note.
    SKIP_EXPRESSIONS_WITHOUT_NOTES :: 0x1;
    SKIP_DECLARATIONS :: 0x2;
    SKIP_PROCEDURE_HEADERS :: 0x4;
    SKIP_PROCEDURE_BODIES :: 0x8;
    SKIP_STRUCTS :: 0x10;
    SKIP_OTHERS :: 0x20;
    // Fill `Polymorph_Report.records` and `Run_Directive_Report.records`.
    DO_PERFORMANCE_REPORT_POLYMORPHS :: 0x1000;
    DO_PERFORMANCE_REPORT_RUNS :: 0x2000;
}

// What `compiler_set_type_info_flags` changes about a struct's `Type_Info`.
// Sources: [@code-12, meta/module.jai:163]
Type_Info_Flags :: enum_flags u32 {
    // Leave the members out.
    NO_TYPE_INFO :: 0x1;
    // Describe procedure members as `*void`.
    PROCEDURES_ARE_VOID_POINTERS :: 0x2;
}

// The compiler's version, as `compiler_get_version_info` reports it.
// Sources: [@code-314, build/build.jai:309], [@code-452, module.jai:533], [@code-12, meta/module.jai:162]
Version_Info :: struct {
    major: s32;
    minor: s32;
    micro: s32;
}

// A preset of settings for `set_optimization`.
// Sources: [@code-70, first.jai:257], [@code-302, first.jai:61], [@code-344, build.jai:102]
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
// Sources: [@code-33, modules/Raddbg/module.jai:184], [@code-110, modules/raddbg_markup/module.jai:184], [@code-55, module.jai:183]
Data_Segment :: struct {}

// Where `add_global_data` puts bytes.
// Sources: [@code-322, compiler/add_data_segment.jai:77], [@code-176, examples/30/30.15_global_data.jai:13], [@code-66, multi.jai:30]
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
// Sources: [@code-322, compiler/add_data_segment.jai:68]
Data_Segment_Characteristics :: enum_flags u32 {
    READ :: 0x1;
    WRITE :: 0x2;
    EXECUTE :: 0x4;
    // The bytes are zero.
    ZEROED :: 0x8;
}

// The segment a `Global_Data_Segment_Info` describes.
Global_Data_Segment_Tag :: enum u16 {
    BSS :: 0;
    DATA :: 1;
    RDATA :: 2;
    USER :: 5;
}

// One block of the program's global data.
Global_Data_Segment_Info :: struct {
    segment_tag: Global_Data_Segment_Tag;
    data: [] u8;
}

// The global data of a program: a version stamp and the description of each data segment.
Global_Data_Info :: struct {
    version_stamp: u64;
    segment_info: [] Global_Data_Segment_Info;
}

// The type table and the global data of a program. The compiler writes this in a fixed order: `type_table`, then
// `global_data_info`.
Runtime_Info :: struct {
    type_table: [] *Type_Info;
    global_data_info: *Global_Data_Info;
}

// Build options

// Every setting of a build. Get a copy with `get_build_options`, change it and give it back with `set_build_options`.
//
// The settings under `Commonly_Propagated` are the ones `copy_commonly_propagated_fields` copies from one options value to
// another.
// Sources: [@code-70, first.jai:14], [@code-341, first.jai:5], [@code-140, build.jai:321]
Build_Options :: struct {
    output_type: Output_Type = .EXECUTABLE;
    output_executable_name: string;
    output_path: string;
    intermediate_path: string;
    entry_point_name: string = "main";
    append_executable_filename_extension := true;

    // A pointer-sized number a metaprogram can keep with its options; the compiler does not read it.
    user_data_u64: u64;
    // Text a metaprogram can keep with its options; the compiler does not read it.
    user_data_string: string;
    // Bytes for the machine settings of the target CPU. See `Machine_Options_X86` in the Machine module.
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

    // The arguments of the command line after the `-` that ends the compiler's own arguments.
    compile_time_command_line: [] string;
    additional_linker_arguments: [] string;
    use_custom_link_command := false;
    disable_redzone := false;
    enable_frame_pointers := true;

    backend: Backend = .LLVM;
    llvm_options: LLVM_Options;
    x64_options: X64_Options;

    using Commonly_Propagated: struct {
        os_target: Operating_System_Tag = OS;
        cpu_target: CPU_Tag = CPU;
        minimum_os_version: struct {
            major: s32;
            minor: s32;
        };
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

        text_output_flags: Text_Output_Flags = .ERRORS | .WARNINGS | .LOGS;
        use_ansi_color := true;
        use_visual_studio_message_format := false;
        use_natvis_compatible_types := false;
        debug_for_expansions := false;

        // The folders `#import` searches for modules.
        import_path: [] string;
    }

    Backend :: enum u32 {
        LLVM :: 0;
        X64 :: 1;
    }

    // What a build produces: nothing, an executable, a dynamic library, a static library or an object
    // file.
    // Sources: [@code-341, first.jai:21], [@code-140, build.jai:449], [@code-229, input_poll_tests.jai:12]
    Output_Type :: enum u32 {
        NO_OUTPUT :: 0;
        EXECUTABLE :: 1;
        DYNAMIC_LIBRARY :: 2;
        STATIC_LIBRARY :: 3;
        OBJECT_FILE :: 4;
    }

    Text_Output_Flags :: enum_flags u32 {
        ERRORS :: 0x1;
        WARNINGS :: 0x2;
        LOGS :: 0x4;
    }
}

// Settings of the LLVM backend, found at `Build_Options.llvm_options`.
// Sources: [@code-176, examples/30/30.10_generate_llvm_bitcode.jai:14], [@code-126, first.jai:31], [@code-95, module.jai:20]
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
// Sources: [@code-95, module.jai:20]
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
// Sources: [@code-95, module.jai:21]
Llvm_Machine_Code_Optimization_Setting :: enum u32 {
    UNSET :: 0;
    NONE :: 1;
    LESS :: 2;
    DEFAULT :: 3;
    AGGRESSIVE :: 4;
}

// Options that apply to x64 targets only. `enable_unix_runtime_frame_information` makes the
// generated code carry the frame information that unwinding needs on Unix targets.
// Sources: [@code-12, meta/module.jai:89]
X64_Options :: struct {
    enable_unix_runtime_frame_information := false;
}

// The options `set_build_options_dc` can change while a build runs.
// Sources: [@code-70, first.jai:39], [@code-341, first.jai:26], [@code-140, build.jai:324]
Build_Options_During_Compile :: struct {
    write_added_strings: bool;
    append_executable_filename_extension: bool;
    interactive_bytecode_debugger: bool;
    // Set to change the output name or folder; an empty string keeps the current one.
    output_executable_name: string;
    output_path: string;
    // Added to `additional_linker_arguments`.
    append_linker_arguments: [] string;
    do_output: bool;
}

// Plugins

// A piece of a metaprogram that watches a build. The default metaprogram creates the plugins named by `+Name` arguments,
// calls their hooks and passes them every message. A plugin type starts with `using base: Metaprogram_Plugin`.
// Sources: [@code-168, build.jai:145], [@code-371, build.jai:43], [@code-422, day1/first.jai:14]
Metaprogram_Plugin :: struct {
    // The workspace the plugin watches.
    workspace: Workspace;

    // Reads the plugin's options. Return false to stop the build.
    init: (plugin: *Metaprogram_Plugin, options: [] string) -> bool;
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
// Sources: [@code-213, src/ui/persist_controls.jai:252], [@code-209, ir_pipeline/ir_lowering.jai:1176], [@code-12, meta/module.jai:157]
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
    POSTFIX_DEREFERENCE :: 169;
    ARRAY_SUBSCRIPT :: 500;
}

// The first part of every syntax node. Cast a `*Code_Node` to the struct that `kind` names.
// Sources: [@code-302, tests/tests.jai:82], [@code-339, run.jai:115], [@code-414, system.jai:198]
Code_Node :: struct {
    kind: Kind;
    // The file the node was read from.
    enclosing_load: *Message_File;
    // Where the node starts (`l0`, `c0`) and ends (`l1`, `c1`), counted from 1.
    l0: s32;
    c0: s32;
    l1: s32;
    c1: s32;
    // A number that identifies the node among the nodes of one message.
    serial: s64;
    // The type of the node's value, when it has been type checked.
    type: *Type_Info;
    node_flags: Node_Flags;

    Node_Flags :: enum_flags u32 {
        // The argument was written `..value`.
        EXPRESSION_IS_SPREAD :: 0x1;
        ALLOWED_BY_CONTEXT :: 0x4;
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
    }
}

// A name. A polymorphic variable (`$T`) is an identifier with `DEFINES_POLYMORPH_VARIABLE`.
// Sources: [@code-414, system.jai:199], [@code-93, module.jai:295], [@code-190, module.jai:55]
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
        HAS_SCOPE_MODIFIER :: 0x40;
        // `$$name`.
        DEFINES_BAKED_POLYMORPH_VARIABLE :: 0x80;
        // `$T/interface`.
        HAS_INTERFACE_RESTRICTION :: 0x100;
    }
}

// `context`.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:142], [@code-156, module.jai:28], [@code-12, meta/module.jai:142]
Code_Context :: struct {
    using #as base: Code_Node = .{ kind = .CONTEXT };
}

// A number, string, boolean, array, struct or pointer written in the code. A number is in `_s64`, `_u64` or `_float64`
// (the same eight bytes); `value_flags` says which.
// Sources: [@code-176, examples/26/26.36_changing_ast.jai:19], [@code-213, src/ui/persist_controls.jai:281], [@code-209, ir_pipeline/ir_lowering.jai:1369]
Code_Literal :: struct {
    using #as base: Code_Node = .{ kind = .LITERAL };
    value_type: Value_Type;
    value_flags: Value_Flags;

    using values: union {
        _u64: u64;
        _s64: s64;
        _float64: float64;
        _string: string;
    }

    array_literal_info: *Code_Array_Literal_Info;
    struct_literal_info: *Code_Struct_Literal_Info;
    pointer_literal_info: *Code_Pointer_Literal_Info;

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
    }
}

// The members of `.[...]`.
// Sources: [@code-158, parser.jai:493], [@code-209, ir_pipeline/ir_lowering.jai:270], [@code-12, meta/module.jai:129]
Code_Array_Literal_Info :: struct {
    element_type: *Code_Node;
    array_members: [] *Code_Node;
    alignment: *Code_Node;
    array_literal_flags: Flags;

    Flags :: enum_flags u32 {
        // The element type was not written.
        ELEMENT_TYPE_INFERRED :: 0x1;
    }
}

// The members of `.{...}`. A member written `name = value` is a binary `=` operator.
// Sources: [@code-155, otherModules/Dynamic_Callback/utils.jai:304], [@code-158, examples/code_field_inventory.jai:10], [@code-12, meta/module.jai:128]
Code_Struct_Literal_Info :: struct {
    type_expression: *Code_Node;
    arguments: [] *Code_Node;
}

// The value of a pointer literal in the code. `pointer_literal_type` says which kind it is, and
// `data_pointer` holds the address of a `DATA_POINTER` literal.
// Sources: [@code-155, otherModules/Dynamic_Callback/utils.jai:348], [@code-158, parser.jai:6095], [@code-12, meta/module.jai:130]
Code_Pointer_Literal_Info :: struct {
    pointer_literal_type: Pointer_Literal_Type;
    data_pointer: *void;

    Pointer_Literal_Type :: enum u32 {
        UNINITIALIZED :: 0;
        DATA_POINTER :: 1;
        // `null`.
        CONSTANT_VALUE :: 2;
    }
}

// A unary operator applied to `subexpression`. `operator_type` says which operator.
// Sources: [@code-203, modules/jaidown/scanner/try.jai:27], [@code-213, src/ui/persist_controls.jai:251], [@code-12, meta/module.jai:138]
Code_Unary_Operator :: struct {
    using #as base: Code_Node;
    operator_type: Operator_Type;
    subexpression: *Code_Node;
}

// A binary operator, an assignment, a member access (`.`) or an index (`ARRAY_SUBSCRIPT`). In `.name` with no value on the
// left, `left` is null.
// Sources: [@code-38, modules/Sill/plugin.jai:133], [@code-203, modules/jaidown/scanner/try.jai:100], [@code-12, meta/module.jai:139]
Code_Binary_Operator :: struct {
    using #as base: Code_Node = .{ kind = .BINARY_OPERATOR };
    operator_type: Operator_Type;
    left: *Code_Node;
    right: *Code_Node;
}

// One argument of a call or a return, with its name when it was written `name = value`.
// Sources: [@code-176, examples/26/26.23_get_variable_name.jai:8], [@code-53, build.jai:21], [@code-52, build.jai:21]
Code_Argument :: struct {
    using #as base: Code_Node;
    expression: *Code_Node;
    name: *Code_Ident;
}

// A procedure call. `procedure_expression` is what is called, `arguments_unsorted` and
// `arguments_sorted` are the arguments, and `resolved_procedure_expression` is the procedure the
// call resolved to.
// Sources: [@code-176, examples/26/26.23_get_variable_name.jai:6], [@code-90, module.jai:115], [@code-122, server/src/modules/Ast_Visitor.jai:126]
Code_Procedure_Call :: struct {
    using #as base: Code_Node = .{ kind = .PROCEDURE_CALL };
    procedure_expression: *Code_Node;
    // The arguments in the order they were written.
    arguments_unsorted: [] *Code_Argument;
    // The arguments in the order of the procedure's parameters.
    arguments_sorted: [] *Code_Node;
    resolved_procedure_expression: *Code_Node;
}

// A cast of `expression` to `target_type`. `cast_flags` say how it was written.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:250], [@code-203, modules/jaidown/scanner/try.jai:29], [@code-12, meta/module.jai:134]
Code_Cast :: struct {
    using #as base: Code_Node;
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
    }
}

// Statements between braces. `members` are the declarations among them.
// Sources: [@code-190, module.jai:35], [@code-182, module.jai:177], [@code-122, server/src/modules/Ast_Visitor.jai:80]
Code_Block :: struct {
    using #as base: Code_Node;
    block_type: Block_Type;
    block_flags: Block_Flags;
    members: [] *Code_Declaration;
    statements: [] *Code_Node;

    Block_Type :: enum u32 {
        UNKNOWN :: 0;
        IMPERATIVE_BLOCK :: 1;
        DECLARATION_BLOCK :: 2;
    }

    Block_Flags :: enum_flags u32 {
        NO_ARRAY_BOUNDS_CHECK :: 0x1;
        NO_ARITHMETIC_OVERFLOW_CHECK :: 0x2;
    }
}

// An `if`, an `ifx`, a `#if` or a `switch` (an `if` with `IS_SWITCH_STATEMENT` whose `then_block` holds `Code_Case`s).
// Sources: [@code-190, module.jai:96], [@code-122, server/src/modules/Ast_Visitor.jai:150], [@code-156, module.jai:32]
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
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:160], [@code-156, module.jai:36], [@code-12, meta/module.jai:137]
Code_Case :: struct {
    using #as base: Code_Node;
    condition: *Code_Node;
    then_block: *Code_Block;
    marked_as_fallthrough: bool;
}

// A `while` loop that runs `block` as long as `condition` holds.
// Sources: [@code-190, module.jai:100], [@code-122, server/src/modules/Ast_Visitor.jai:145], [@code-156, module.jai:30]
Code_While :: struct {
    using #as base: Code_Node;
    condition: *Code_Node;
    block: *Code_Block;
}

// A `for` loop. `iteration_expression_right` is the end of a range (`a..b`).
// Sources: [@code-190, module.jai:103], [@code-122, server/src/modules/Ast_Visitor.jai:174], [@code-156, module.jai:42]
Code_For :: struct {
    using #as base: Code_Node = .{ kind = .FOR };
    iteration_expression: *Code_Node;
    iteration_expression_right: *Code_Node;
    ident_it: *Code_Ident;
    ident_it_index: *Code_Ident;
    // The declarations of `it` and `it_index`, flagged `IS_ITERATOR`.
    // Sources: [@code-361, src/yield.jai:1027]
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
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:156], [@code-156, module.jai:34], [@code-12, meta/module.jai:147]
Code_Loop_Control :: struct {
    using #as base: Code_Node;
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
// Sources: [@code-53, build.jai:17], [@code-52, build.jai:17], [@code-12, meta/module.jai:105]
Code_Return :: struct {
    using #as base: Code_Node;
    arguments_unsorted: [] *Code_Argument;
    arguments_sorted: [] *Code_Node;
    return_flags: Return_Flags;

    Return_Flags :: enum_flags u32 {
        IS_BACKTICKED :: 0x1;
    }
}

// A `defer` of `block`. `is_backticked` is set when it was written with a backtick.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:336], [@code-156, module.jai:120], [@code-12, meta/module.jai:125]
Code_Defer :: struct {
    using #as base: Code_Node;
    block: *Code_Block;
    is_backticked: bool;
}

// `using` of an expression, or the `using` of a parameter. A filter is `only(...)`, `except(...)` or `map(...)`.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:340], [@code-156, module.jai:122], [@code-12, meta/module.jai:124]
Code_Using :: struct {
    using #as base: Code_Node;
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
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:298], [@code-156, module.jai:97], [@code-12, meta/module.jai:143]
Code_Push_Context :: struct {
    using #as base: Code_Node;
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
// Sources: [@code-414, system.jai:206], [@code-291, module.jai:94], [@code-190, module.jai:26]
Code_Declaration :: struct {
    using #as base: Code_Node;
    name: string;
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
        // Sources: [@code-361, src/yield.jai:961]
        IS_ITERATOR :: 0x8;
        // A member a struct got from `using`, not one written in its body.
        // Sources: [@code-38, modules/Sill/plugin.jai:203], [@code-128, modules/ctags/module.jai:70]
        IS_IMPORTED :: 0x10;
        IS_UNINITIALIZED :: 0x80;
        SCOPE_FILE :: 0x80000;
        IS_GLOBAL :: 0x100000;
        AUTO_VALUE_BAKE :: 0x4000;
        HAS_SCOPE_MODIFIER :: 0x200000;
    }
}

// `a, b := f()`. The names are in `comma_separated_assignment`; the type, value and flags are in `declaration_properties`.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:329], [@code-156, module.jai:118], [@code-12, meta/module.jai:109]
Code_Compound_Declaration :: struct {
    using #as base: Code_Node;
    comma_separated_assignment: *Code_Comma_Separated_Arguments;
    declaration_properties: *Code_Declaration;
    alignment_expression: *Code_Node;
}

// A comma separated list, such as the left side of `a, b := f();`. Each item is a node with a
// modifier.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:226], [@code-156, module.jai:56], [@code-12, meta/module.jai:144]
Code_Comma_Separated_Arguments :: struct {
    using #as base: Code_Node;
    arguments: [] *Code_Comma_Separated_Argument;
}

// One item of a comma separated list: `node`, and a `modifier` that says whether this statement
// declares its name.
// Sources: [@code-158, parser.jai:507]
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
// Sources: [@code-302, tests/tests.jai:172], [@code-168, build.jai:259], [@code-339, run.jai:186]
Code_Note :: struct {
    using #as base: Code_Node;
    text: string;
}

// A type written in the code: `*T`, `[N] T`, `[] T`, `[..] T`, `#type ...`, a procedure type or a name.
// Sources: [@code-38, modules/Sill/plugin.jai:119], [@code-203, modules/jaidown/scanner/try.jai:104], [@code-12, meta/module.jai:113]
Code_Type_Instantiation :: struct {
    using #as base: Code_Node;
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
    }
}

// A procedure's signature. `body_or_null` is null for a declaration without a body.
// Sources: [@code-302, tests/tests.jai:83], [@code-168, build.jai:27], [@code-339, run.jai:116]
Code_Procedure_Header :: struct {
    using #as base: Code_Node;
    name: string;
    arguments: [] *Code_Declaration;
    parameter_usings: [] *Code_Using;
    returns: [] *Code_Declaration;
    constants_block: *Code_Block;
    foreign_function_name: string;
    library_identifier: *Code_Ident;
    modify_directives: [] *Code_Directive_Modify;
    deprecation_string: string;
    body_or_null: *Code_Procedure_Body;
    procedure_flags: Procedure_Flags;
    notes: [] *Code_Note;
}

// The body of a procedure: its `header` and the `block` that runs.
// Sources: [@code-190, module.jai:266], [@code-122, server/src/modules/Ast_Visitor.jai:121], [@code-156, module.jai:24]
Code_Procedure_Body :: struct {
    using #as base: Code_Node = .{ kind = .PROCEDURE_BODY };
    header: *Code_Procedure_Header;
    block: *Code_Block;
    body_flags: Procedure_Body_Flags;
}

// Properties of a procedure body.
// Sources: [@code-426, Profiler/metaprogram.jai:134]
Procedure_Body_Flags :: enum_flags u32 {
    // `compiler_modify_procedure` has already replaced the statements of this body.
    ALREADY_MODIFIED :: 0x1;
}

// A struct. `block` holds the members, `arguments_block` the parameters of a polymorphic struct,
// `constants_block` its constants and `notes` the notes on it.
// Sources: [@code-414, system.jai:220], [@code-190, module.jai:249], [@code-182, module.jai:176]
Code_Struct :: struct {
    using #as base: Code_Node;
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
// Sources: [@code-150, module.jai:825], [@code-122, server/src/modules/Ast_Visitor.jai:200], [@code-12, meta/module.jai:114]
Code_Enum :: struct {
    using #as base: Code_Node;
    block: *Code_Block;
    internal_type_inst: *Code_Type_Instantiation;
    external_type: *Type_Info_Enum;
    notes: [] *Code_Note;
    marked_as_complete: bool;
    marked_as_specified: bool;
    is_flags: bool;
}

// Directives

// A `#run`: the `expression` or `procedure` that runs at compile time. For `#assert`,
// `assertion_string` and `message` describe the check.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:268], [@code-156, module.jai:80], [@code-12, meta/module.jai:140]
Code_Directive_Run :: struct {
    using #as base: Code_Node;
    // The procedure to run, when it is not an expression of the tree.
    procedure: *Code_Node;
    expression: *Code_Node;
    flags: Flags;
    // For `#assert`, the text of the condition and the message.
    assertion_string: string;
    message: *Code_Node;

    Flags :: enum_flags u32 {
        // The node is an `#assert`.
        ASSERTION :: 0x1;
    }
}

// A `#code` directive: `expression` is the code it quotes and `code_flags` say how it was written.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:272], [@code-156, module.jai:82], [@code-12, meta/module.jai:117]
Code_Directive_Code :: struct {
    using #as base: Code_Node;
    expression: *Code_Node;
    code_flags: Flags;

    Flags :: enum_flags u32 {
        // `#code,null`.
        NULL :: 0x2;
    }
}

// An `#insert`: `expression` is the code to insert. `scope_redirection` is the scope it is inserted
// into, and the `_replacement` members are what stands in for `break`, `continue` and `remove`
// inside it.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:348], [@code-156, module.jai:127], [@code-12, meta/module.jai:122]
Code_Directive_Insert :: struct {
    using #as base: Code_Node;
    expression: *Code_Node;
    scope_redirection: *Code_Node;
    break_replacement: *Code_Node;
    continue_replacement: *Code_Node;
    remove_replacement: *Code_Node;
}

// An `#exists` query about `query_expression`, with an optional `sync_expression`.
// Sources: [@code-158, parser.jai:325], [@code-122, server/src/modules/Ast_Visitor.jai:364], [@code-156, module.jai:133]
Code_Directive_Exists :: struct {
    using #as base: Code_Node;
    query_expression: *Code_Node;
    sync_expression: *Code_Node;
}

// A `#bake_arguments` or `#bake_constants` applied to `procedure_call`. `bake_type` says which.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:283], [@code-156, module.jai:88], [@code-12, meta/module.jai:153]
Code_Directive_Bake :: struct {
    using #as base: Code_Node;
    procedure_call: *Code_Procedure_Call;
    bake_type: Bake_Type;

    Bake_Type :: enum u32 {
        // `#bake_constants`.
        CONSTANTS_BAKE :: 0;
        // `#bake_arguments`.
        PARAMETER_VALUE_BAKE :: 1;
    }
}

// A `#bytes` directive whose bytes come from `expression`.
// Sources: [@code-158, parser.jai:322], [@code-122, server/src/modules/Ast_Visitor.jai:234], [@code-156, module.jai:60]
Code_Directive_Bytes :: struct {
    using #as base: Code_Node;
    expression: *Code_Node;
}

// `#location`, `#location(x)`, `#caller_location` or `#caller_code`.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:315], [@code-156, module.jai:109], [@code-12, meta/module.jai:119]
Code_Directive_Location :: struct {
    using #as base: Code_Node;
    expression: *Code_Node;
    is_caller_location: bool;
    is_caller_code: bool;
}

// A `#procedure_name` directive. `argument` is its argument.
// Sources: [@code-158, parser.jai:335], [@code-122, server/src/modules/Ast_Visitor.jai:357], [@code-156, module.jai:129]
Code_Directive_Procedure_Name :: struct {
    using #as base: Code_Node;
    argument: *Code_Node;
}

// An `#add_context` directive; `expression` is the declaration added to the context.
// Sources: [@code-380, module.jai:625], [@code-158, parser.jai:320], [@code-156, module.jai:113]
Code_Directive_Add_Context :: struct {
    using #as base: Code_Node;
    expression: *Code_Node;
}

// A `#modify` directive. `block` is the code that checks or changes the arguments of a polymorphic
// procedure.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:287], [@code-156, module.jai:90], [@code-12, meta/module.jai:150]
Code_Directive_Modify :: struct {
    using #as base: Code_Node;
    block: *Code_Block;
}

// An `#overlay` directive that applies `declaration_or_using` to `target_expression`.
// Sources: [@code-158, parser.jai:333], [@code-122, server/src/modules/Ast_Visitor.jai:377], [@code-156, module.jai:140]
Code_Directive_Overlay :: struct {
    using #as base: Code_Node;
    target_expression: *Code_Node;
    declaration_or_using: *Code_Node;
}

// A scope directive such as `#scope_file`. `scope_type` says which.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:308], [@code-156, module.jai:105], [@code-12, meta/module.jai:151]
Code_Directive_Scope :: struct {
    using #as base: Code_Node;
    scope_type: Scope_Type;

    Scope_Type :: enum u32 {
        EXPORT :: 0;
        FILE :: 1;
        INTERNAL :: 2;
    }
}

// A `#through` directive.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:262], [@code-156, module.jai:75], [@code-12, meta/module.jai:115]
Code_Directive_Through :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_THROUGH };
}

// A `#load`. `short_name` is the file name as written and `fully_pathed_filename` the file it
// resolved to.
// Sources: [@code-158, parser.jai:329], [@code-122, server/src/modules/Ast_Visitor.jai:265], [@code-156, module.jai:77]
Code_Directive_Load :: struct {
    using #as base: Code_Node;
    short_name: string;
    fully_pathed_filename: string;
}

// `#import`. The parameters in the first parentheses are `module_parameters_call`, those after `#program` are
// `program_parameters_call`.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:255], [@code-156, module.jai:71], [@code-12, meta/module.jai:141]
Code_Directive_Import :: struct {
    using #as base: Code_Node;
    name: string;
    module_parameters_call: *Code_Procedure_Call;
    program_parameters_call: *Code_Procedure_Call;
}

// A `#module_parameters` directive. `module_parameters`, `program_parameters` and `common_code` are
// the nodes it holds.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:319], [@code-156, module.jai:111], [@code-12, meta/module.jai:152]
Code_Directive_Module_Parameters :: struct {
    using #as base: Code_Node;
    module_parameters: *Code_Node;
    program_parameters: *Code_Node;
    common_code: *Code_Node;
}

// Inline assembly. The compiler keeps its parts as attributes (`Syntax_Key`), not as members.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:280], [@code-156, module.jai:86], [@code-12, meta/module.jai:126]
Code_Asm :: struct {
    using #as base: Code_Node;
}

// Nodes the compiler does not produce yet. They are kept so that code written for them can cast and read them.

// A directive such as `#foo x` that the compiler does not know. Its name and argument are attributes.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:345], [@code-156, module.jai:124], [@code-12, meta/module.jai:155]
Code_Placeholder :: struct {
    using #as base: Code_Node = .{ kind = .PLACEHOLDER };
}

// A directive that names the type of the context.
// Sources: [@code-158, parser.jai:324], [@code-122, server/src/modules/Ast_Visitor.jai:369], [@code-156, module.jai:135]
Code_Directive_Context_Type :: struct {
    using #as base: Code_Node = .{ kind = .DIRECTIVE_CONTEXT_TYPE };
}

// A `#library` directive that names the native library `name`.
// Sources: [@code-158, parser.jai:328], [@code-122, server/src/modules/Ast_Visitor.jai:291], [@code-156, module.jai:92]
Code_Directive_Library :: struct {
    using #as base: Code_Node;
    name: string;
}

// A `#poke_name` directive on `expression`.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:276], [@code-156, module.jai:84], [@code-12, meta/module.jai:118]
Code_Directive_Poke_Name :: struct {
    using #as base: Code_Node;
    expression: *Code_Node;
}

// A `#wildcard` directive. It has no members of its own.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:361], [@code-156, module.jai:131], [@code-12, meta/module.jai:121]
Code_Directive_Wildcard :: struct {
    using #as base: Code_Node;
}

// A query about the expression `expression_to_query`.
// Sources: [@code-158, parser.jai:341], [@code-122, server/src/modules/Ast_Visitor.jai:294], [@code-156, module.jai:95]
Code_Expression_Query :: struct {
    using #as base: Code_Node;
    expression_to_query: *Code_Node;
}

// A query about the type `type_to_query`.
// Sources: [@code-158, parser.jai:356], [@code-122, server/src/modules/Ast_Visitor.jai:311], [@code-156, module.jai:107]
Code_Type_Query :: struct {
    using #as base: Code_Node;
    type_to_query: *Code_Node;
}

// An extraction of a value from `from`.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:230], [@code-156, module.jai:58], [@code-12, meta/module.jai:145]
Code_Extract :: struct {
    using #as base: Code_Node;
    from: *Code_Node;
}

// A variable argument list made from `expressions`.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:238], [@code-156, module.jai:62], [@code-12, meta/module.jai:146]
Code_Make_Varargs :: struct {
    using #as base: Code_Node;
    expressions: [] *Code_Node;
}

// The overload a call resolved to: `result` stands in for `source_expression`.
// Sources: [@code-158, examples/code_field_inventory.jai:11], [@code-122, server/src/modules/Ast_Visitor.jai:372], [@code-156, module.jai:138]
Code_Resolved_Overload :: struct {
    using #as base: Code_Node;
    source_expression: *Code_Node;
    result: *Code_Node;
}

// One name of a scope and the `declaration` it refers to.
// Sources: [@code-38, modules/Sill/plugin.jai:182], [@code-361, src/yield.jai:1075], [@code-12, meta/module.jai:108]
Code_Scope_Entry :: struct {
    name: string;
    declaration: *Code_Declaration;
}

// A type definition. `type_expression` is the type it defines.
// Sources: [@code-122, server/src/modules/Ast_Visitor.jai:188], [@code-156, module.jai:45], [@code-12, meta/module.jai:149]
Code_Type_Definition :: struct {
    using #as base: Code_Node;
    type_expression: *Code_Node;
}

// Several results of one operation, used inside the compiler.
Code_Nodes :: struct {
    nodes: [] *Code_Node;
}
