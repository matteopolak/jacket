// test: only(.WINDOWS)
// A developer prompt names the Visual C++ toolset in `VCToolsInstallDir`; discovery uses it before
// searching the installed instances.
#import "Basic";
#import "File";
#import "Windows_Utf8";
R :: #import "Windows_Resources";

main :: () {
    toolset := tprint("%/prompt-toolset", get_working_directory());

    make_directory_if_it_does_not_exist(tprint("%/lib/x64", toolset), recursive = true);
    assert(write_entire_file(tprint("%/lib/x64/vcruntime.lib", toolset), ""));
    assert(_wputenv_s(utf8_to_wide("VCToolsInstallDir"), utf8_to_wide(tprint("%\\", toolset))) == 0);

    library, linker := R.find_visual_studio_in_a_ridiculous_garbage_way();

    assert(library == tprint("%/lib/x64", toolset), "library: %", library);
    assert(linker == tprint("%/bin/Hostx64/x64", toolset), "linker: %", linker);
}

#scope_file

// The prompt's variables are in the C runtime's environment, which discovery reads; SetEnvironmentVariableW
// does not reach that copy.
_wputenv_s :: (name: *u16, value: *u16) -> s32 #c_call #foreign Crt;
Crt :: #library,system "ucrt";

// Cites: [@jblow-stream-2019-01-29-compiler-programming-finishing-visual-studio, 0:22:59]
//= exit 0
