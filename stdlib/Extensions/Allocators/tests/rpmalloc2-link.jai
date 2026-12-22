// test: only(.LINUX,.MACOS,.WINDOWS) skip_on(mode = .CHECK, reason = "its #run links the programs it builds")
// rpmalloc 2.0 is linked only into programs that use it, and links beside the `rpmalloc` module's 1.4.
#import "Basic";
#import "String";
#import "Extensions/Testing";
#import "Extensions/Allocators";
Old :: #import "rpmalloc"(USE_RAW = true);
C :: #import "Compiler";
F :: #import "File";
#import "Extensions/System";

OTHER_ALLOCATORS :: #string JAI
#import "Basic";
#import "Extensions/Allocators";
main :: () {
    arena: Frame_Arena; init(*arena, 1024); free(*arena);
    stack: Stack_Allocator; init(*stack, 1024); free(*stack);
    tlsf: Tlsf; init(*tlsf, 4096); free(*tlsf);
    pool: Object_Pool(s64); init(*pool, 4); free(*pool);
    #if OS == .LINUX || OS == .MACOS {
        heap := make_heap(); free(alloc(8,, mimalloc_allocator),, mimalloc_allocator); free(heap);
    }
}
JAI

WITH_RPMALLOC2 :: #string JAI
#import "Basic";
#import "Extensions/Allocators";
main :: () {
    free(alloc(8,, rpmalloc2_allocator),, rpmalloc2_allocator);
}
JAI

// The libraries the compiler hands the linker for a program of this source, in one string. The compiler only lists them
// for a custom link command, which here links nothing.
linked_libraries :: (name: string, source: string) -> string {
    // Its own folder for each compile: under `--interp` every test process builds this, at the same time as the others.
    output := output_path(tprint("rpmalloc2-link/%-%", name, process_id()));

    assert(F.make_directory_if_it_does_not_exist(output, true));

    workspace := C.compiler_create_workspace(name);
    options := C.get_build_options(workspace);
    options.output_path = output;
    options.output_executable_name = name;
    options.use_custom_link_command = true;
    C.set_build_options(options, workspace);
    C.compiler_begin_intercept(workspace);
    C.add_build_string(source, workspace);

    libraries: [..] string;

    while true {
        message := C.compiler_wait_for_message();

        if message.kind == .PHASE {
            phase := cast(*C.Message_Phase) message;

            if phase.phase == .READY_FOR_CUSTOM_LINK_COMMAND {
                for phase.system_libraries array_add(*libraries, copy_string(it));
                for phase.user_libraries array_add(*libraries, copy_string(it));
                phase.linker_exit_code = 0;
                C.compiler_custom_link_command_is_complete(phase.workspace);
            }
        }

        if message.kind == .COMPLETE {
            assert((cast(*C.Message_Complete) message).error_code == 0, "% builds", name);
            break;
        }
    }

    C.compiler_end_intercept(workspace);

    return join(..libraries, "\n");
}

LIBRARIES_WITHOUT :: #run,host linked_libraries("other-allocators", OTHER_ALLOCATORS);
LIBRARIES_WITH :: #run,host linked_libraries("with-rpmalloc2", WITH_RPMALLOC2);

only_users_link_rpmalloc2 :: () {
    expect(contains(LIBRARIES_WITH, "rpmalloc2"), LIBRARIES_WITH);
    expect(!contains(LIBRARIES_WITHOUT, "rpmalloc2"), LIBRARIES_WITHOUT);
} @test

// Both allocators in one program: each serves its own blocks.
both_rpmallocs_link :: () {
    Old.rpmalloc_allocator_proc(.STARTUP, 0, 0, null, null);

    old := cast(*u8) Old.rpmalloc_allocator_proc(.ALLOCATE, 4096, 0, null, null);
    new := cast(*u8) alloc(4096,, rpmalloc2_allocator);

    require_not_null(old);
    require_not_null(new);
    memset(old, 1, 4096);
    memset(new, 2, 4096);
    expect_equal(old[4095], cast(u8) 1);
    expect_equal(new[4095], cast(u8) 2);
    expect(rpmalloc2_usable_size(new) >= 4096);

    free(new,, rpmalloc2_allocator);
    Old.rpmalloc_allocator_proc(.FREE, 0, 0, old, null);
    Old.rpmalloc_allocator_proc(.SHUTDOWN, 0, 0, null, null);
} @test
