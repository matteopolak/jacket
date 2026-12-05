// Compiles C and C++ sources into object files, libraries and executables while the program compiles, using
// the host's native toolchain.
//
// [build_cpp] is the general entry point; [build_cpp_static_lib], [build_cpp_dynamic_lib] and
// [build_cpp_executable] fix the output kind. [enum_cpp_files] lists the sources in a folder and
// [free_cpp_files] releases that list. [build_universal_macos_binary] builds for arm64 and x86_64 and merges
// the results.
//
// Each build reports failure as a compile error at the caller and returns false. Only the host's own operating
// system can be targeted. The compiler and archiver come from the `CC`, `CXX` and `AR` environment variables,
// or from the platform's default tools.

#assert OS == .MACOS || OS == .LINUX || OS == .WINDOWS, "BuildCpp currently supports native host toolchains";

// What [build_cpp] produces.
// Sources: [@kevinw/peel, modules/CMake_Module/module.jai:57]
Build_Type :: enum {
    STATIC_LIBRARY; // `.a`, or `.lib` on Windows.
    DYNAMIC_LIBRARY; // `.dylib` on macOS, `.dll` on Windows, `.so` elsewhere.
    EXECUTABLE; // No extension, or `.exe` on Windows.
    OBJ_FILE; // `.o`, or `.obj` on Windows. Takes exactly one source file.
}

// Calls [build_cpp] with `type` set to `.STATIC_LIBRARY`.
// Sources: [@blanktiger/jai-stb_truetype, generate.jai:95], [@dirthutgames/emberborn-voxel, modules/ogt_vox/generate.jai:35], [@cyanmargh/raylib-jai-universal, sandbox/Raylib_natchuz/generate.jai:55]
build_cpp_static_lib :: #bake_arguments build_cpp(type = .STATIC_LIBRARY);
// Calls [build_cpp] with `type` set to `.DYNAMIC_LIBRARY`.
// Sources: [@gufnz/jai, oldModules/Thekla_Atlas/generate.jai:126], [@davidcolson/photon, modules/treesitter/generate.jai:57], [@blanktiger/jai-stb_truetype, generate.jai:93]
build_cpp_dynamic_lib :: #bake_arguments build_cpp(type = .DYNAMIC_LIBRARY);
// Calls [build_cpp] with `type` set to `.EXECUTABLE`.
// Sources: [@jblow-stream-2022-11-01-delivering-value-people, 0:34:52], [@spanzeri/jai-slang-bindings, test/build_android.jai:182]
build_cpp_executable :: #bake_arguments build_cpp(type = .EXECUTABLE);

#load "cpp.jai";
