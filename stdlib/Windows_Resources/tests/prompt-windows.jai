// test: only(.WINDOWS)
// A developer prompt names the Visual C++ toolset in `VCToolsInstallDir`; discovery uses it before
// searching the installed instances.
#import "Basic";
#import "File";
#import "Windows";
#import "Windows_Utf8";
R :: #import "Windows_Resources";

main :: () {
    toolset := tprint("%/prompt-toolset", get_working_directory());

    make_directory_if_it_does_not_exist(tprint("%/lib/x64", toolset), recursive = true);
    assert(write_entire_file(tprint("%/lib/x64/vcruntime.lib", toolset), ""));
    assert(SetEnvironmentVariableW(utf8_to_wide("VCToolsInstallDir"), utf8_to_wide(tprint("%\\", toolset))) != 0);

    library, linker := R.find_visual_studio_in_a_ridiculous_garbage_way();

    assert(library == tprint("%/lib/x64", toolset), "library: %", library);
    assert(linker == tprint("%/bin/Hostx64/x64", toolset), "linker: %", linker);
}
