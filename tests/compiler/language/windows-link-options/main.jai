// Public build options are LINK syntax on Windows. The compiler selects the
// equivalent arguments for the actual target linker and compiler driver.
#import "Compiler";

#run {
    if OS == .WINDOWS {
        options := get_build_options();
        options.additional_linker_arguments = string.[
            "/SUBSYSTEM:windows",
            "/ENTRY:mainCRTStartup",
        ];
        set_build_options(options);
    }
}

program_result :: () -> int {
    return 0;
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";
// Ours: how jaic maps build options onto the Windows linker and compiler driver
