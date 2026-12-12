// Sets the options that go with an optimization level: bounds and cast checks, the LLVM optimization settings, inlining and so on. `preserve_debug_info` keeps or drops debug information.
//
// ```jai
// options: Build_Options;
// set_optimization(*options, .OPTIMIZED);
// assert(options.array_bounds_check == .OFF);
// set_optimization(*options, .DEBUG);
// assert(options.array_bounds_check == .ON);
// ```
// Sources: [@corruptmemory/jai-wayland, first.jai:257], [@orangelightning219/jai-format, first.jai:61], [@rubenbala/uppies, build.jai:102]
set_optimization :: (build_options: *C.Build_Options, type: C.Optimization_Type, preserve_debug_info := true) {
    debug := type == .DEBUG || type == .VERY_DEBUG;
    if debug {
        build_options.array_bounds_check = .ON;
        build_options.cast_bounds_check = .FATAL;
        build_options.null_pointer_check = .ON;
        build_options.llvm_options.bitcode_optimization_setting = .O0;
        build_options.llvm_options.machine_code_optimization_setting = .NONE;
    } else {
        build_options.array_bounds_check = .OFF;
        build_options.cast_bounds_check = .OFF;
        build_options.null_pointer_check = .OFF;

        if type == .OPTIMIZED {
            build_options.llvm_options.bitcode_optimization_setting = .O2;
            build_options.llvm_options.machine_code_optimization_setting = .DEFAULT;
        } else if type == .VERY_OPTIMIZED {
            build_options.llvm_options.bitcode_optimization_setting = .O3;
            build_options.llvm_options.machine_code_optimization_setting = .AGGRESSIVE;
        } else if type == .OPTIMIZED_SMALL {
            build_options.llvm_options.bitcode_optimization_setting = .OS;
            build_options.llvm_options.machine_code_optimization_setting = .DEFAULT;
        } else {
            build_options.llvm_options.bitcode_optimization_setting = .OZ;
            build_options.llvm_options.machine_code_optimization_setting = .AGGRESSIVE;
        }
    }

    build_options.llvm_options.disable_inlining = debug;
    build_options.llvm_options.enable_tail_calls = !debug;
    build_options.llvm_options.enable_loop_unrolling = !debug;
    build_options.llvm_options.enable_slp_vectorization = type == .VERY_OPTIMIZED;
    build_options.llvm_options.enable_loop_vectorization = type == .VERY_OPTIMIZED;
    build_options.llvm_options.enable_split_modules = debug;
    build_options.x64_options.enable_unix_runtime_frame_information = debug;
    build_options.enable_frame_pointers = build_options.os_target == .MACOS || debug || preserve_debug_info;
    build_options.llvm_options.preserve_debug_info = preserve_debug_info;
    if !preserve_debug_info build_options.emit_debug_info = .NONE;
}

// Sets the LLVM optimization from a numeric level, 0 to 3, and a size level: 0 for speed, 1 for small code, 2 or more for the smallest code.
//
// ```jai
// options: Build_Options;
// set_optimization_level(*options, 3, 0);
// assert(options.llvm_options.bitcode_optimization_setting == .O3);
// ```
// Sources: [@kevinw/jai-shooter, first.jai:42], [@kujukuju/contiguousjsonjai, example/run.jai:18]
set_optimization_level :: (build_options: *C.Build_Options, level: s32, size_level: s32) {
    if size_level >= 2 {
        build_options.llvm_options.bitcode_optimization_setting = .OZ;
    } else if size_level == 1 {
        build_options.llvm_options.bitcode_optimization_setting = .OS;
    } else if level <= 0 {
        build_options.llvm_options.bitcode_optimization_setting = .O0;
    } else if level == 1 {
        build_options.llvm_options.bitcode_optimization_setting = .O1;
    } else if level == 2 {
        build_options.llvm_options.bitcode_optimization_setting = .O2;
    } else {
        build_options.llvm_options.bitcode_optimization_setting = .O3;
    }

    if level <= 0 {
        build_options.llvm_options.machine_code_optimization_setting = .NONE;
    } else if level == 1 {
        build_options.llvm_options.machine_code_optimization_setting = .LESS;
    } else if level == 2 {
        build_options.llvm_options.machine_code_optimization_setting = .DEFAULT;
    } else {
        build_options.llvm_options.machine_code_optimization_setting = .AGGRESSIVE;
    }

    build_options.optimization_level = ifx level > 0 then .RELEASE else .DEBUG;
}

// Copies the options that a workspace passes on to the workspaces it creates (`Build_Options.Commonly_Propagated`) from `a` to `b`.
// Sources: [@evocn/graphics, modules/ctags/module.jai:136], [@rubenbala/uppies, build.jai:98], [@corruptmemory/understanding-graphics-apis, first.jai:184]
copy_commonly_propagated_fields :: (a: C.Build_Options, b: *C.Build_Options) {
    b.Commonly_Propagated = a.Commonly_Propagated;
}

// Allocates a number literal node with the value `v`, for building code by hand.
//
// ```jai
// literal := make_integer_literal(42);
// assert(literal._s64 == 42 && literal.kind == .LITERAL);
// ```
// Sources: [@gufnz/jai, otherModules/Dynamic_Callback/dynamic_procedure_call.jai:372], [@stuart-mouse/jai-reflect, tagged_union.jai:244], [@stuart-mouse/jai-utils, dynamic_procedure_call.jai:358]
make_integer_literal :: (v: s64) -> *C.Code_Literal {
    result := Basic.New(C.Code_Literal);
    result.kind = .LITERAL;
    result.value_type = .NUMBER;
    result.value_flags = .IS_A_NUMBER;
    result._s64 = v;
    if v < 0 result.value_flags |= .MINUS_SIGN;

    return result;
}

// Allocates a string literal node holding a copy of `s`.
//
// ```jai
// literal := make_string_literal("hi");
// assert(literal._string == "hi");
// ```
// Sources: [@gufnz/jai, otherModules/Dynamic_Callback/utils.jai:268], [@tracemyers/big-mango, build.jai:490], [@acoto87/jai-modules, meta/module.jai:206]
make_string_literal :: (s: string) -> *C.Code_Literal {
    result := Basic.New(C.Code_Literal);
    result.kind = .LITERAL;
    result.value_type = .STRING;
    result._string = Basic.copy_string(s);

    return result;
}

// Returns the file, line and column where `c` was written, as a `Source_Code_Location`.
// Sources: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 0:02:03], [@grouflon/yae-jai, compile_time.jai:581], [@breush/lava-jai, modules/Sill/plugin.jai:215]
make_location :: (c: *C.Code_Node) -> Source_Code_Location {
    if !c return .{};
    return .{ get_filename(c), c.l0, c.c0 };
}

// Returns the full path of the file `node` was loaded from, or an empty string.
// Sources: [@jblow-stream-delivering-value-people, 1:15:54], [@orangelightning219/jai-format, tests/tests.jai:81], [@evocn/graphics, modules/ctags/module.jai:56]
get_filename :: (node: *C.Code_Node) -> string {
    if !node || !node.enclosing_load return "";
    return node.enclosing_load.fully_pathed_filename;
}

// Splits a file path into its name without the extension and its folder (with the trailing slash).
//
// ```jai
// name, folder := get_basename_and_path("src/lib/parser.jai");
// assert(name == "parser" && folder == "src/lib/");
// ```
// Sources: [@jblow-stream-2021-04-16-default-metaparty, 2:28:59], [@breush/lava-jai, modules/Chamber/file-formats/spirv.jai:374], [@n00bmind/reflector, build.jai:123]
get_basename_and_path :: (input_name: string) -> (basename: string, path: string) {
    split: s64 = -1;
    for c, i: input_name if c == #char "/" || c == #char "\\" split = i;

    name := string.{ input_name.count - split - 1, input_name.data + split + 1 };
    path := string.{ split + 1, input_name.data };

    // The extension is dropped; a leading dot is part of the name, not an extension.
    for < index: 1..name.count - 1 {
        if name[index] == #char "." {
            name.count = index;
            break;
        }
    }

    return name, path;
}

// True if the struct `info` is, or starts with a `#as using` member that is, a struct called `base_name`.
//
// - first_call: `true` for a direct call. A procedure that follows a `using` member itself passes `false`; the answer is the same either way.
// Sources: [@hasexd/jai-test, src/ECS.jai:4], [@irvingwash/metal, build.jai:300], [@ivo-balbaert/the_way_to_jai, examples/16/16.5_is_subclass_of.jai:33]
is_subclass_of :: (info: *Type_Info, base_name: string, first_call := true) -> bool {
    return has_base_type(info, base_name);
}

// Returns the source spelling of an operator, such as `"=="` or `"<<"`.
//
// ```jai
// assert(operator_to_string(.IS_EQUAL) == "==");
// ```
// Sources: [@gufnz/jai, print_precedences.jai:64], [@stuart-mouse/jai-utils, procedure_info.jai:338], [@sl3dge78/jaiboy, compiler/codegen.jai:832]
operator_to_string :: (op: C.Operator_Type) -> string {
    return operator_text(cast(s32) op);
}

#scope_file
C :: #import "Compiler";
Basic :: #import "Basic";
