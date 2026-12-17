// Ours: the phases in which an Icon plugin is initialized and shut down
#import "Basic";
I :: #import "Icon";
C :: #import "Compiler";

Capture :: struct {
    count: int;
    errors: int;
}

capture :: (text: string, data: *void, info: Log_Info) {
    assert(text.count > 0);
    counts := cast(*Capture) data;
    counts.count += 1;
    if (info.common_flags & .ERROR) != 0 counts.errors += 1;
}

#run verify_phase();

verify_phase :: () {
    plugin := I.get_plugin();

    assert(plugin != null);
    defer plugin.shutdown(plugin);
    options: [2] string = .["-icon", "borrowed.ico"];

    assert(plugin.init(plugin, options));
    counts: Capture;

    push_context {
        context.logger = capture;
        context.logger_data = *counts;
        phase := C.Message_Phase.{};
        phase.kind = .PHASE;
        phase.workspace = -1;
        phase.executable_name = "original-output";
        phase.phase = .PRE_WRITE_EXECUTABLE;
        I.message(plugin, cast(*C.Message) *phase);
        assert(counts.count == 0);
        phase.phase = .POST_WRITE_EXECUTABLE;
        I.message(plugin, cast(*C.Message) *phase);

        // Compile-time code of a cross build runs on a host-OS compiler, so OS can be Windows
        // while the workspace targets another system, and the plugin then only logs a note.
        windows_target := false;

        #if OS == .WINDOWS && BUILD_OS == .WINDOWS {
            windows_target = C.get_build_options(phase.workspace).os_target == .WINDOWS;
        }

        if windows_target {
            // The ICO is deliberately absent. File fails quietly, so only Icon reports it.
            assert(counts.count == 1 && counts.errors == 1);
        } else assert(counts.count == 1 && counts.errors == 0);
    }
}

main :: () {
    print("ok\n");
}

//= exit 0
