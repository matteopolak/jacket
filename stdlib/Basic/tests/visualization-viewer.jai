// test: only(.LINUX,.MACOS) serial skip_on(mode = .INTERP, reason = "it runs its own executable as the program the viewer watches")
// The memory visualizer's channel as its viewer sees it: each run of a program connects, and one update after many
// allocations does not take time that grows with their square.
// Ours: what a viewer sees on the memory visualizer's channel
#import "Basic";
#import "Process";
#import "Shared_Memory_Channel";
#import "String";
System :: #import "Extensions/System";
P :: #import "Protocol_For_Memory_Visualization";
V :: #import "Basic"()(MEMORY_DEBUGGER = true);

writer :: (blocks: int) {
    V.memory_visualizer_per_frame_update();

    for 1..blocks V.alloc(16);

    V.vis_update();
}

// Reads what has arrived and returns how many times a writer said hello.
drain :: (channel: *Read_Channel) -> int {
    hellos := 0;

    while true {
        found, fatal, message := reader_poll_for_message(channel);

        if fatal || !found return hellos;

        if (cast(*P.Vis_Protocol_Tag) message.user_read_pointer).* == .RESET_AND_TELL_VERSION hellos += 1;

        reader_done_with_message(*message);
    }

    return hellos;
}

main :: () {
    arguments := get_command_line_arguments();

    if arguments.count > 1 {
        writer(ifx arguments[1] == "many" then 100000 else 10);
        return;
    }

    // This program is instrumented too. Updating by hand, before the channel exists, keeps its allocations from
    // connecting it to its own channel.
    memory_visualizer_per_frame_update();
    V.memory_visualizer_per_frame_update();

    ok, channel := reader_create_channel(P.MEMORY_VISUALIZATION_CHANNEL_NAME, 4 * 1024 * 1024);

    assert(ok);

    defer reader_release_channel(*channel);

    for blocks: string.["few", "few", "many", "few"] {
        // The test runner's words first, under an emulator: the host cannot start this program by itself.
        command: [..] string;

        defer array_free(command);
        for split(System.environment_variable("JACKET_TEST_RUNNER"), "\n",, temp) if it.count array_add(*command, it);

        array_add(*command, arguments[0], blocks);

        result := run_command(..command);

        assert(result.exit_code == 0);
        print("% connected: %\n", blocks, drain(*channel) > 0);
    }
}

//= stdout
//| few connected: true
//| few connected: true
//| many connected: true
//| few connected: true
