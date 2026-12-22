// test: only(.LINUX,.MACOS,.WINDOWS) skip_on(mode = .CHECK, reason = "its #run links the program it builds")
// A program that uses rpmalloc 2.0 ends cleanly while its other threads are still taking and handing back heaps.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/System";
Exit_Compiler :: #import "Compiler";
Exit_File :: #import "File";

// A worker sets the library up, so the main thread is an ordinary one to it, then `main` returns under threads that
// keep starting and ending.
EXITS_WHILE_BUSY :: #string JAI
#import "Basic";
#import "Extensions/Allocators";
T :: #import "Thread";

allocate :: (thread: *T.Thread) -> s64 {
    free(alloc(64,, rpmalloc2_allocator),, rpmalloc2_allocator);
    return 0;
}

run :: (thread: *T.Thread) {
    if !T.thread_init(thread, allocate) return;
    T.thread_start(thread);
    T.thread_is_done(thread, -1);
    T.thread_deinit(thread);
}

spawn :: (unused: *T.Thread) -> s64 {
    while true {
        thread: T.Thread;
        run(*thread);
    }

    return 0;
}

first: T.Thread;
spawners: [4] T.Thread;

main :: () {
    run(*first);

    block := alloc(64,, rpmalloc2_allocator);

    for *spawners {
        if T.thread_init(it, spawn) T.thread_start(it);
    }

    sleep_milliseconds(5);
    free(block,, rpmalloc2_allocator);
    print("done\n");
}
JAI

build_program :: (name: string, source: string) -> string {
    // Its own folder for each compile: under `--interp` every test process builds this, at the same time as the others.
    output := output_path(tprint("rpmalloc2-exit/%-%", name, process_id()));

    assert(Exit_File.make_directory_if_it_does_not_exist(output, true));

    workspace := Exit_Compiler.compiler_create_workspace(name);
    options := Exit_Compiler.get_build_options(workspace);
    options.output_path = output;
    options.output_executable_name = name;
    Exit_Compiler.set_build_options(options, workspace);
    Exit_Compiler.compiler_begin_intercept(workspace);
    Exit_Compiler.add_build_string(source, workspace);

    while true {
        message := Exit_Compiler.compiler_wait_for_message();

        if message.kind == .COMPLETE {
            assert((cast(*Exit_Compiler.Message_Complete) message).error_code == 0, "% builds", name);
            break;
        }
    }

    Exit_Compiler.compiler_end_intercept(workspace);

    suffix := ifx OS == .WINDOWS then ".exe" else "";

    return copy_string(tprint("%/%%", output, name, suffix));
}

PROGRAM :: #run,host build_program("exits-while-busy", EXITS_WHILE_BUSY);

exits_while_other_threads_allocate :: () {
    for 0..49 {
        result := run(PROGRAM, timeout_ms = 30_000);
        defer free_run(*result);

        require(succeeded(result), tprint("run %: % % %", it, result.status, result.code, result.err));
        require_equal(result.out, "done\n");
    }
} @test
