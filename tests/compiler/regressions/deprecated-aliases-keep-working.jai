// The standard library's older names are deprecated aliases: each warns and still means what it
// stands for.
#import "Basic";
#import "Compiler";

main :: () {
    a, b := 1, 2;

    Swap(*a, *b);
    assert(a == 2 && b == 1);

    assert(get_time() >= 0);

    text := tprint("%", 7);

    assert(__temporary_allocator.proc == temp.proc);
    assert(text == "7");

    kind: Build_Output_Type = .DYNAMIC_LIBRARY;

    assert(kind == Build_Options.Output_Type.DYNAMIC_LIBRARY);

    ARGUMENTS :: #run compiler_get_command_line_arguments().count;

    assert(ARGUMENTS == #run get_build_options().compile_time_command_line.count);
}
// Ours: jaic's deprecation warnings for the standard library's older names
