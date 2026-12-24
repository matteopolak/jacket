// Public data contract of the Bindings_Generator model.

// Stands for the system include directories of the C compiler when it is added to `system_include_paths`.
//
// A list with no system include path gets the compiler's own directories ([get_default_system_include_paths]); a
// list with paths gets only those. [generate_bindings] and `normalize_options` replace this constant, at its
// place, with the compiler's directories, so a program can add its own paths and keep the defaults. Later
// copies of the constant are dropped.
//
// ```jai,only(linux, macos, windows) no_run
// options: Generate_Bindings_Options;
// array_add(*options.system_include_paths, "vendor/include");
// array_add(*options.system_include_paths, GENERATOR_DEFAULT_SYSTEM_INCLUDE_PATH);
// ```
// Sources: [@rluba/jai-postgres, generate.jai:60], [@ivo-balbaert/the_way_to_jai, examples/30/cpp_library/first.jai:69], [@kujukuju/jaibullet, generate.jai:10]
GENERATOR_DEFAULT_SYSTEM_INCLUDE_PATH :: "<default system include paths>";

// Describes the headers to bind and how the bindings are written. Pass it to [generate_bindings],
// `generate_bridge` or `run_generator`.
//
// The declarations give the default of each field; the generator reads the collections and does not free
// them. `source_files` lists the headers. Options without source files produce output with no declarations,
// which is not an error. `normalize_options` fills in the defaults that depend on the target, such as the
// system include directories.
//
// A C function or function pointer declared with empty parentheses, as `int f();` is, is bound as taking no parameters.
// Sources: [@gabrielmfern/forbear, build.jai:342], [@orangelightning219/jai-modules, assimp/generate.jai:31], [@lainlayer/xchatger, first.jai:26]
Generate_Bindings_Options :: struct #type_info_none {
    os := TARGET_OS;
    cpu := CPU;
    library_search_paths: [..] string;
    libraries: [..] Library;
    system_library_search_paths: [..] string;
    system_libraries: [..] Library;
    libnames: [..] string; // Deprecated: use `libraries`.
    libpaths: [..] string; // Deprecated: use `library_search_paths`.
    system_library_names: [..] string; // Deprecated: use `system_libraries`.
    system_library_paths: [..] string; // Deprecated: use `system_library_search_paths`.
    static_library_suffix: string;
    shared_library_suffix: string;
    system_include_paths: [..] string;
    include_paths: [..] string;
    source_files: [..] string;
    extra_clang_arguments: [..] string;
    path_fragments_to_treat_as_non_system_paths: [..] string;
    system_types_to_include: [..] string;
    log_ignored_system_declarations := false;
    flatten_namespaces: [..] string;
    // C++ namespaces that stand for a C library, as {namespace, prefix}: the members of `MTL` are written at file scope
    // under their C names, `MTLPixelFormat` for `MTL::PixelFormat`, with the values of its enums. A function or variable
    // binds to the symbol of that name, and the C++ functions of the namespace's records, which the library does not
    // have, are left out.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // array_add(*options.namespace_prefixes, .["MTL", "MTL"]); // `namespace MTL { void Start(); }` is `MTLStart :: () #foreign lib;`
    // ```
    namespace_prefixes: [..][2] string;
    // Reads C++ classes that wrap Objective-C objects, whose last base class is `objc_object`, as the Objective-C classes
    // and protocols they stand for. A method that only sends a message is written as `objective_c` headers' methods are,
    // named for its selector, and the class's other functions are left out and named in its comment. The headers name a
    // selector with a variable set to `sel_registerName(...)`, and a class with one set to `objc_lookUpClass(...)`; a
    // wrapper of a name they do not look up is a protocol, whose methods take any object.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.objc_message_wrappers = true; // a method sending `setLabel:` is `setLabel :: (self: *Fence, label: *NSString)`
    // ```
    objc_message_wrappers := false;
    // With `objc_message_wrappers`, the class an Objective-C class inherits from when its wrapper does not say, as {class,
    // superclass}.
    objc_superclasses: [..][2] string;
    // Gives a packed record the alignment of its members when none of them moves and the size stays, for headers that pack
    // a record only to restate one a C header declares without packing.
    align_packed_records := false;
    default_namespace_flags: Declaration_Flags;
    strip_prefixes: [..] string;
    generate_enums_from_macros_with_prefixes: [..] string;
    convert_macro_value_to_enum_callback: #type (decl: *Declaration) -> enum_name: string;
    strip_enum_prefixes := true;
    auto_detect_enum_prefixes := true;
    enum_prefix_delimiter := "_";
    alias_original_enum_names := true;
    strip_enum_values_with_suffix: string;
    strip_enum_value_prefixes: [..][2] string;
    typedef_prefixes_to_unwrap: [..] string;
    macro_prefixes_to_unwrap: [..] string;
    // Headers whose path holds one of these have their related integer macros written as enums as well. Macros are
    // related when their names share the part up to the first `_` (`AI_PASSIVE`, `AI_CANONNAME`) and at least three
    // of them have known values. The group is an `enum_flags` when its values are bits to combine, and an `enum`
    // otherwise; each macro also stays a constant under its C name.
    infer_macro_enums: [..] string;
    // Integer typedefs written as an enum of the macros that name their values, as {typedef, macro prefix, header}:
    // `{"clockid_t", "CLOCK_", "/time.h"}` writes `clockid_t` as an enum of the integer type whose members are the
    // `CLOCK_*` macros defined in a header whose path holds `/time.h`, named without the shared prefix (`MONOTONIC`) and
    // also under the macro's name (`CLOCK_MONOTONIC :: MONOTONIC;`), so both `clockid_t.MONOTONIC` and
    // `clockid_t.CLOCK_MONOTONIC` work. Each macro also stays a constant, and a macro whose value is not an integer that
    // fits the type is no member. A typedef of a C enum keeps its members and gets the macro that names each as a
    // constant beside it (`CLOCK_MONOTONIC` for `_CLOCK_MONOTONIC`). When the headers declare nothing of that name, the
    // macros are written as an enum of that name: `{"SDL_InitFlags", "SDL_INIT_", "/sdl.h"}` adds
    // `SDL_InitFlags :: enum_flags u32 { VIDEO :: 32; SDL_INIT_VIDEO :: VIDEO; }`, an `enum_flags` when the values are
    // bits to combine, and an `s32` enum when one is negative. The header is matched against the path the generator
    // reports, in lower case.
    typedef_enums_from_macros: [..][3] string;
    // Writes an integer typedef as an enum of the constants named for it, as `typedef_enums_from_macros` does for macros:
    // `static const Flags Flags_A = 1;` and its siblings are the members of `Flags`, as flags when they are bits.
    typedef_enums_from_constants := false;
    // Writes an integer typedef as an enum when the headers give it named values in one of the standard ways, with no
    // list of names:
    //
    // 1. A C enum whose enumerators a macro also names (`#define CLOCK_MONOTONIC _CLOCK_MONOTONIC`) reads under that
    //    name too, as `clockid_t.CLOCK_MONOTONIC`.
    // 2. Integer macros that follow an integer typedef at once, in the same header, under a prefix whose last word the
    //    typedef's name holds, are its values: `typedef Uint32 SDL_InitFlags;` and then `#define SDL_INIT_VIDEO 0x20u`.
    // 3. Integer macros under the prefix the typedef's name stands for, found by dropping a trailing `_t`, `id` and
    //    `Flags` and writing the words in capitals with `_` between them: `clockid_t` has `CLOCK_*` and `SDL_WindowFlags`
    //    has `SDL_WINDOW_*`. A prefix that several typedefs stand for is nobody's (but `<x>id_t` beats `<x>_t`).
    // 4. A typedef `XFlags` of an integer next to a C enum `XFlagBits` is that enum, written as `enum_flags`:
    //    `typedef VkFlags VkQueueFlags;` and `VkQueueFlagBits`.
    //
    // For 2 and 3 the type is an enum of the typedef's integer type whose members are the macros, an `enum_flags` when
    // the values are bits (`typedef_enums_from_macros` describes the members), and at least three macros must have
    // integer values that fit it. Each macro also stays a constant. A typedef that a rule of `typedef_enums_from_macros`
    // names is left to that rule, and nothing changes with `c_enum_emulation`, which keeps enums as integers. Parameters
    // and members of the typedef's type take the enum from then on, so an integer variable needs a cast.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.infer_integer_enums = true; // `typedef int clockid_t;` and `#define CLOCK_*` make `clockid_t :: enum s32`
    // ```
    infer_integer_enums := false;
    // Logs the groups that `infer_integer_enums` leaves as constants because the headers do not place them: macros under
    // a prefix that several typedefs stand for, and a run of macros after a typedef whose name does not mention them.
    log_unplaced_enums := true;
    // Writes a C enum as an `enum_flags` when its values are bits to combine: at least three single bits and no value
    // that is not a combination of them. Every `enum_flags` has an unsigned type of the size the compiler gave the enum,
    // so flags are one type on every system, whether its compiler makes C enums signed or not.
    bit_enums_are_flags := false;
    move_struct_functions_to_global_scope := false;
    omit_global_declarations := false;
    strip_flags := Strip_Flags.FUNCTIONS_WITH_VALIST | .SYMBOLS_WITH_UNKNOWN_FOREIGN_LIBS;
    log_stripped_declarations := true;
    try_to_preserve_comments := true;
    // Copies the comments of headers inside an Apple SDK, a folder that holds `SDKSettings.json`, as those of other
    // headers are. They are Apple's text, so by default only the declarations of such a header are written.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.keep_apple_sdk_comments = true; // for bindings that stay on this machine
    // ```
    keep_apple_sdk_comments := false;
    generate_library_declarations := true;
    generated_library_path_prefix := "";
    add_generator_command := true;
    header := "";
    footer := "";
    c_enum_emulation := false;
    // With `c_enum_emulation`, an enum is its integer type and each member an untyped integer constant, as C treats them.
    c_enum_integers := false;
    // Also writes each member of a C enum as an untyped integer constant under its C name, after the enum, as C programs
    // use them: `FLAG_A :: 1;` beside `Flags :: enum_flags u32 { A :: 1; FLAG_A :: A; }`. A constant passes where a
    // parameter or member has the enum's type, and combines with `|`, so code written for C keeps compiling when the
    // enum is a type. A macro of the same name already declares the constant.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.enum_values_as_constants = true; // `enum Flags { FLAG_A = 1 }` adds `FLAG_A :: 1;`
    // ```
    enum_values_as_constants := false;
    // With `enum_values_as_constants`, the enums, by their C names, whose constants take the enum's type instead of
    // being untyped: `FLAG_A :: Flags.A;`. Combining them gives the enum, so `flags := FLAG_A | FLAG_B` passes where a
    // parameter takes `Flags`; a variable of the enum's integer type needs a cast to combine with them. Leave out an
    // enum whose constants are used with plain integers.
    typed_enum_constants: [..] string;
    // Also writes, after each function that takes a text as a pair of pointers to `const` characters, `text_begin` and
    // `text_end` or `text` and `text_end`, a procedure of the same name that takes a `string` in their place and passes its
    // bounds, so `AddText(position, color, "text")` needs no terminated string.
    string_pair_overloads := false;
    // Writes the system types that a written declaration names: their records and typedefs, down to builtin types.
    bind_referenced_system_types := false;
    prepare_all_structs_for_inheritance := false;
    generate_compile_time_struct_checks := true;
    // A variadic function with a printf format (`__attribute__((format(printf, N, M)))`) is bound as `<name>_CFormat`,
    // and `<name>` takes a Jai format string and its arguments, formats them with `sprint` and passes the text to C as
    // `"%.*s"`, so a `%` in the text is shown as written: `Text("% FPS", 60)`.
    generate_printf_wrappers := true;
    generate_c_style_api_for_vtable := true;
    generate_vtable_helpers := true;
    generate_bitfield_helpers := true;
    add_overloaded_const_and_ref_comments := true;
    add_placeholders_for_unresolved_types := true;
    mimic_spacing_flags := Mimic_Spacing_Flags.ALL;
    get_func_args_for_printing: Get_Function_Arguments_For_Printing_Func = _default_get_func_args_for_printing;
    will_print_bindings: #type ();
    // Called for each declaration before the output is written, to change it or to leave it out. A function-like macro or a
    // macro that names a type comes as a `MACRO_DEFINITION` without an expression: it can only be left out.
    visitor: Declaration_Visitor;
    visitor_with_data: Declaration_Visitor_With_Data;
    visitor_data: *void;
    // Says whether the caller may leave out `argument` of `function`, as a header's annotation or other metadata
    // records. A pointer argument that is optional, with every argument after it optional too, is written with the
    // default `null`, so a call can end before them. Visitors run after it and can change the result.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // is_optional :: (function: *Declaration, argument: *Declaration, data: *void) -> bool {
    //     return argument.name == "overlapped"; // `read :: (handle: *void, overlapped: *Overlapped = null)`
    // }
    // options.optional_argument = is_optional;
    // ```
    optional_argument: Optional_Argument_Func;
    optional_argument_data: *void;
    log_unsupported := false;
    // Binds a macro whose value is written through a function-like macro, such as `#define V1 MAKE_VERSION(1, 0)`, as the
    // value the compiler reads for it. Off by default, so a program that writes such a constant itself does not get it twice.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.bind_function_like_macro_uses = true; // `CENTER :: 805240832;` for `#define CENTER CENTER_DISPLAY(0)`
    // ```
    bind_function_like_macro_uses := false;
    // Writes a function-like macro as an `inline` procedure when its body gives the types of its parameters: a cast of
    // the parameter, a function or another such macro it is passed to, or a typed constant or such a macro's result it is
    // combined with. The result has the type the compiler gives a call, and a comparison is a `bool`. A macro whose types
    // the body does not give is left out. A comma expression runs each part and returns the last, and an assignment
    // returns nothing. `log_unsupported` logs why a macro is left out.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.bind_function_like_macros = true; // `#define MAJOR(v) ((unsigned) (v) >> 22)` is `MAJOR :: inline (v: u32) -> u32`
    // ```
    bind_function_like_macros := false;
    // Writes a macro that is another name for a C type as a name for the Jai type.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.bind_type_macros = true; // `Bool :: s32;` for `#define Bool int`
    // ```
    bind_type_macros := false;
    // The types of function-like macros whose body does not give them all, as Jai types. With `bind_function_like_macros`.
    function_like_macro_types: [..] Function_Like_Macro_Types;
    // A type written in place of a parameter type the body gives, as {inferred, written}: Xlib's macros cast the display
    // to `_XPrivDisplay`, and `.["_XPrivDisplay", "*Display"]` makes them take the `*Display` a program holds. The body
    // keeps the cast. With `bind_function_like_macros`.
    function_like_macro_parameter_types: [..][2] string;
    // Writes the functions as members of structs, for a library whose functions a program looks up while it runs, as
    // OpenGL's are. Each struct has a `bool` for each section of the headers it takes, to say whether the library has
    // it, and a procedure pointer for each function in one. A section is `#ifndef NAME`, `#define NAME 1` and what
    // follows until the `#endif`. A function outside the sections is a pointer too when the headers have a
    // `PFN<NAME>PROC` type for it; the others are in every struct as foreign procedures, as every library has them.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // array_add(*options.procedure_tables, .{ name = "GL_Core", sections = .["GL_VERSION_*", "GL_KHR_debug"] });
    // ```
    procedure_tables: [..] Procedure_Table;
    // The functions a header defines `static`, as `static inline` helpers, have no symbol in the library. With a prefix,
    // each is bound to a wrapper symbol named `<prefix><name>` instead, and `generate_static_wrappers` writes the C source
    // of the wrappers, to compile into the library. The two options after it complete a wrapper's declaration: the
    // specifiers before its return type (`SDL_DECLSPEC` exports it) and the calling convention before its name (`SDLCALL`).
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.static_wrapper_prefix = "JAI_"; // `static inline int clamp(int v)` is `clamp :: (v: s32) -> s32 #foreign lib "JAI_clamp"`
    // ```
    // Gives the members of a record the values a header's initializer macro for it sets, as the defaults of the Jai
    // record. A macro whose value is a record, as `#define POINT_INIT ((Point) { 1, 2 })` is, gives each member its
    // initializer in order; a member a macro leaves zero gets no default, and a record member a macro initializes
    // with a record of its own gets that record's values. The macro itself is not bound.
    //
    // ```jai,only(linux, macos, windows) no_run
    // options: Generate_Bindings_Options;
    // options.member_defaults_from_initializer_macros = true; // `Point :: struct { x: s32 = 1; y: s32 = 2; }`
    // ```
    member_defaults_from_initializer_macros := false;
    static_wrapper_prefix: string;
    static_wrapper_specifiers: string;
    static_wrapper_convention: string;
    // The name of the C++ procedure `generate_inline_definitions` writes. A program that links two libraries with such a
    // source needs a name of its own for each. The bindings leave out the inline functions the source cannot use, such as
    // protected and `static` ones.
    inline_definitions_name: string;
    // Members to add to records, for names that code uses and the header lacks. Each is laid over a member the record
    // has, so both read and write the same bytes: `.{ record = "_OVERLAPPED", member = "Offset64", type = "u64", over = "Offset" }`
    // writes `#overlay (Offset) Offset64: u64`. The generator stops with a message naming the entry when the record or
    // `over` does not exist, when the record already has a member of that name, or when the type would reach past the
    // end of the struct or union that holds `over`.
    member_overlays: [..] Member_Overlay;
}

// One member to add: `member`, of the integer type `type` (`u8` to `u64` or `s8` to `s64`), in the record named
// `record` in the header, laid over the member `over` of that record. `over` is searched through the record's
// anonymous unions and structs, and the new member is added next to it, so it starts at the same byte.
#scope_module
Member_Overlay :: struct {
    record: string;
    member: string;
    type: string;
    over: string;
}
#scope_export

// One struct of `procedure_tables`: its name, and the names of the sections it takes, in which a `*` stands for any text.
// `!` before a name leaves the section out. Without a name to take, it takes all the others.
#scope_module
Procedure_Table :: struct {
    name: string;
    sections: [] string;
}
#scope_export

// The types of the function-like macro `name`: a parameter type or the result that is empty is the one the body gives.
// A macro whose body is a list of statements has no result.
#scope_module
Function_Like_Macro_Types :: struct {
    name: string;
    parameters: [] string;
    result: string;
}
#scope_export

// A library for the bindings to link against, as it is given in the options.
//
// `filename` is the path or name that `os_load_library` searches for. `identifier` is the name of the
// `#library` constant in the output; when empty it is derived from the file name.
// Sources: [@gabrielmfern/forbear, build.jai:359], [@irvingwash/metal, modules/Mini_Audio/generate.jai:45], [@kevinw/peel, modules/CMake_Module/module.jai:286]
Library :: struct {
    filename: string;
    identifier: string;
}

// A library found by `os_load_library`.
//
// `handle` is set for a shared library and is null for a static one, whose `symbol_names` were read from the
// file instead. Symbols of a shared library are looked up through its handle. `full_path` is the path without
// suffix, or the bare name for a system library.
// Sources: [@kujukuju/playdatejai, generate.jai:9]
Library_Info :: struct {
    identifier: string; // Name of the `#library` constant in the output.
    full_path: string;
    #if OS == .WINDOWS {
        handle: W.HMODULE;
    } else {
        handle: *void;
    }
    is_shared_library: bool;
    is_system_library: bool;
    symbol_names: [] string; // Exported names of a static library; empty for a shared one.
    flags: Flags;
    Flags :: enum_flags {
        LINK_ALWAYS // Writes `link_always` on the `#library` directive.
    }
}

#scope_module

// The functions that `generate_bridge` writes wrappers for, collected while walking the output declarations.
//
// `needs_placement_new` is set when a wrapper is a constructor or returns a struct by value, and makes the
// file include `<new>`.
Bridge_Data :: struct {
    functions: [..] *Function;
    needs_placement_new: bool;
}

// The visitors that [omit_cpp_functions_visitor] calls for declarations other than C++ functions.
//
// A pointer to it is the `user_data` of [omit_cpp_functions_visitor]. `visitor_data` is passed to
// `visitor_with_data`.
Cpp_Functions_Visitor_Data :: struct {
    visitor: Declaration_Visitor;
    visitor_with_data: Declaration_Visitor_With_Data;
    visitor_data: *void;
}

#scope_file
#if OS == .WINDOWS W :: #import "internal/bindings/windows-api/types";
