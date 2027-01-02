// Generates Jai declarations for C and C++ headers, parsed with libclang.
//
// Fill a [Generate_Bindings_Options] with the headers in `source_files`, the include paths and the
// libraries to bind against, then call [generate_bindings]: one overload returns the text in a
// `String_Builder`, the other writes it to a file. Both return false when generation fails.
// `generate_bridge` writes C-linkage C++ adapter source for the bound functions instead; compiling
// and linking it is up to the caller.
//
// ```jai,only(linux, macos, windows) no_run
// options: Generate_Bindings_Options;
// array_add(*options.source_files, "mylib.h");
// array_add(*options.libraries, .{ filename = "mylib" });
// if !generate_bindings(options, "mylib.jai") exit(1);
// ```
//
// ## How C declarations are written
//
// - A parameter declared as an array with a length, `int fds[2]`, is a pointer to the array, `*[2] s32`, so `*fds` of a `[2] s32` type-checks. Struct members keep their arrays.
// - A parameter of a union marked `transparent_union` takes the type of the union's first member.
// - An integer macro is an untyped constant. One whose C type is unsigned and whose top bit is set is written with its type, as `cast(u32) (0xffffffff)`, since its value means that only at that width.
// - A macro that is infinity or NaN is written as the bits of its float. A macro that reads `__LINE__`, `__FILE__` or `__func__` is not bound.
// - A macro that names a path of members, such as `#define sa_handler __sigaction_u.__sa_handler`, becomes a member of the record, laid over that path.
//
// Options of [Generate_Bindings_Options] decide the rest, such as enum inference, function-like macros and `static` functions.
//
// ## Targets
//
// `Bindings_Generator` hands one target triple to clang, and clang decides everything about it.
//
// ## Choosing the triple
//
// - Put `-target <triple>` or `--target=<triple>` in `Generate_Bindings_Options.extra_clang_arguments`. The last one wins, as in clang.
// - Otherwise the generator derives a default from `options.os` and `options.cpu`. `internal/target-triple` holds that table and nothing else does; it names x64 and arm64 on Windows, Linux, macOS, iOS and Android. Any other combination needs an explicit triple, and the generator says so.
// - The triple is always passed to clang, on every OS. Clang rejects a triple it does not know; the generator reports that error instead of checking against a list of its own.
//
// ```jai,ignore
// options: Generate_Bindings_Options;
// array_add(*options.source_files, "lvgl.h");
// array_add(*options.extra_clang_arguments, "--target=thumbv7em-none-eabihf");
// array_add(*options.system_include_paths, "arm-none-eabi/include");
// ```
// ## What clang supplies
//
// The pointer width (2, 4 or 8 bytes), the Apple/Windows/Linux family, the Debian multiarch directory (`clang -print-multiarch`) and the layout of every record come from clang's view of the triple. `size_t` is `u32` for `i686-linux-gnu` and `u16` for `avr`.
//
// Passing a triple does not find headers: set `system_include_paths` for a freestanding target, or let the generator ask the C compiler for the include search list of the triple. A list with paths of its own replaces that search list; add `GENERATOR_DEFAULT_SYSTEM_INCLUDE_PATH` to it to keep the compiler's directories at that place.
//
// ## Changing it
//
// - A new default OS/CPU pair goes in `default_target_triple` (`stdlib/internal/target-triple/module.jai`).
// - Do not read `OS`, `CPU` or `size_of(*void)` to learn about the target; use `clang_getTranslationUnitTargetInfo` (`gm_pointer_size` in `stdlib/internal/developer-tools/generator-special-construction.jai`).
// - The native vtable metadata (`generator-vtable-abi.jai`) is only produced for 8-byte pointers on Itanium and MSVC triples; other targets get no vtable metadata.
//
// Tests: `stdlib/Bindings_Generator/tests/targets`.
//
// `Bindings_Generator` emits C++ virtual dispatch tables for single-inheritance classes on 64-bit macOS, Linux and MSVC Windows (x86-64 or arm64). Each slot is a `#type (...) #cpp_method` function pointer, called like a C function with the instance pointer first.
//
// ## How the table is built
//
// `stdlib/internal/developer-tools/generator-record-metadata.jai` builds the table from libclang declarations. It starts from the base's slots, replaces overridden ones, and appends new methods in declaration order (MSVC groups new same-name overloads in reverse). The object points at the first callable slot, after the Itanium offset-to-top and RTTI entries. Omitted methods keep opaque pointer slots so later offsets stay right.
//
// - `<Record>_VTable` lists only the slots its record adds, after `using vtable: <Base>_VTable;`, so an overriding method is the base's slot.
// - A record holds its base as `#as using,except(vtable) <base>: Base;` with `#overlay (<base>) vtable: *Record_VTable;`, so a derived pointer converts to a base pointer and the base's wrappers accept it.
// - If the record's own fields start inside the base's tail padding, the base cannot be embedded (`gm_can_embed_parent`); the record repeats the base's fields and gets its own copy of each inherited wrapper.
// - Only added slots get wrappers (`<Record>_<method>`). `print_struct_vtable` writes the table, the wrappers and `vtable(obj)`.
// - An ancestor the output leaves out, such as the `IUnknown` that a COM interface's header takes from `unknwn.h`, has no wrappers in the file, so every record below it gets that ancestor's wrappers under the ancestor's name: `IUnknown_Release(device)` works with only `d3d11` imported (`stdlib/Bindings_Generator/tests/generator-vtable-omitted-parent.jai`).
//
// Supported signatures are scalars, pointers and small trivial records (alignment at most eight; `stdlib/internal/developer-tools/generator-vtable-abi.jai`). Refused: unions, bitfields, packed or polymorphic record values, records with a user-provided constructor, copy or move constructor or destructor, extended floats, variadic methods, multiple inheritance and virtual bases. Destructors keep two opaque slots on Itanium and one on MSVC and are never callable. A record-returning slot keeps its natural signature on every target. MSVC returns every class or struct from an instance method through a hidden pointer after `this`, on x64 and arm64, whatever its size or shape, and `#cpp_method` supplies that pointer itself.
//
// What is verified:
//
// - Generated text for a Windows target, on any host: `stdlib/Bindings_Generator/tests/generator-windows-vtable-slots.jai` (natural signatures, no hidden parameter, a constructor-bearing record refused).
// - Runtime dispatch of 4, 8, 16 and 24 byte records and float and double HFAs, on the host running the checker. CI runs it in the `programs` leg of the `windows-native` job on each Windows CPU of the tier (`windows_native_matrix` in `tools/ci/ci_changes.py`).
//
// The target triple and the module's `TARGET_OS` must agree.
//
// ## Records aligned as a whole
//
// A record that an `aligned` attribute aligns as a whole becomes `struct #align N`, so C and Jai pass it by value the
// same way on Arm. A member's own alignment stays on the member.
//
// ## `long double`
//
// Where the target's `long double` is wider than 8 bytes, a record member or pointee of it is `[size] u8` with
// the C alignment on the member, so the record's layout is C's. A function that passes one by value is left
// out and reported: C passes it in registers or stack slots of its own.
//
// ## Changing the generator
//
// Change metadata construction and its tests together. Declarations come from the constructed table, and optional helpers call the same slots. Methods flagged `.VIRTUAL` get `virtual_`-prefixed foreign labels in `stdlib/internal/developer-tools/binding-declaration-emission.jai`. Add native C++ fixtures under `stdlib/Bindings_Generator/tests/driven/` that call the generated slots, not only check the text.
//
// ## Running the checker
//
// The checker uses `JAIC` (default: the release build in the cargo target directory, else the debug build), `DEVELOPER_TOOLS_LLVM_PREFIX` (else the LLVM that `toolkit.llvm` finds) and `JACKET_OUTPUT_DIR`. It needs libclang and the checkout's binding helpers (`tools/developer_checks/build_generator_platform.py`, `build_developer_bindings.py`). On Windows it builds an import archive with `llvm-readobj` and `llvm-dlltool`.
//
// ```text
// python3 tools/developer_checks/check_developer_tools.py ManifestChecks.test_check_developer_vtables
// ```
// It generates for Linux and Windows on every host and runs real C++/Jai dispatch on the host at O0, O2 and in the interpreter. Cross-target generation does not exercise the ABI, so run it on each target host too.

#module_parameters(
    // The operating system the generated bindings are for.
    // Sources: [@jblow-stream-2023-11-01-nightpiler, 1:44:39]
    TARGET_OS: type_of(OS) = xx OS
);

#scope_module

Notes :: #import "internal/bindings-comment";

#load "../internal/developer-tools/generator-active-state.jai";

#load "active-context.jai";

// Set to print debugging information while generating.
DO_DEBUG :: false;
// Set to print the alignment calculations of structs.
DEBUG_ALIGNMENT :: false;
// Set to print the layout calculations of bitfields.
DEBUG_BITFIELDS :: false;
// The major version of libclang that the generator is written for.
LIBCLANG_VERSION :: 21;
// The text of one level of indentation in the output.
TAB_STRING :: " ";

// A procedure that visits a declaration and its parent and says how to go on.
Declaration_Visitor :: #type (decl: *Declaration, parent_decl: *Declaration) -> Declaration_Visit_Result;
// A procedure that visits a declaration and its parent, with the `user_data` the caller passed, and
// says how to go on.
Declaration_Visitor_With_Data :: #type (decl: *Declaration, parent_decl: *Declaration, user_data: *void) -> Declaration_Visit_Result;
// A procedure that says whether `argument` of `function` may be left out, with the `user_data` the caller passed.
Optional_Argument_Func :: #type (function: *Declaration, argument: *Declaration, user_data: *void) -> bool;
// A procedure that returns the arguments of a function to print, for the given `mode`.
Get_Function_Arguments_For_Printing_Func :: #type (func: *Function, type: *Function_Type, mode: Arg_Print_Mode) -> [] *Declaration;

#load "model-flags.jai";
#load "native-model.jai";
#load "../internal/bindings/clang-c/declarations.jai";
#load "../internal/bindings/clang-c/declarations-public.jai";
#load "type-model.jai";
#load "declaration-model.jai";
#load "model-helpers.jai";
#load "generation-options.jai";
#load "naming-helpers.jai";
#load "modifiers.jai";
#load "compatibility-names.jai";
#load "compatibility-tokens.jai";
#load "platform-helpers.jai";
#load "emission-helpers.jai";
#load "../internal/developer-tools/bindings-driver.jai";
#load "../internal/developer-tools/binding-literals.jai";
#load "../internal/developer-tools/binding-tree.jai";
#load "../internal/developer-tools/cpp-fragments.jai";
#load "../internal/developer-tools/binding-type-emission.jai";
#load "value-emission.jai";
#load "macro-expressions.jai";
#load "generator-run.jai";
#load "../internal/developer-tools/binding-cursor-source.jai";
#load "../internal/developer-tools/binding-type-queries.jai";
#load "../internal/developer-tools/binding-expression-normalization.jai";
#load "../internal/developer-tools/binding-declaration-visitors.jai";
#load "../internal/developer-tools/binding-model-properties.jai";
#load "../internal/developer-tools/binding-native-properties.jai";
#load "../internal/developer-tools/generator-function-macros.jai";
#load "../internal/developer-tools/generator-interface-identifiers.jai";
#load "../internal/developer-tools/generator-procedure-tables.jai";
#load "../internal/developer-tools/generator-printf-format.jai";
