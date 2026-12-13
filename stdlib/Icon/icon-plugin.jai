#if OS == .WINDOWS Resources :: #import "Windows_Resources";

// The text the plugin prints as its help.
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 1:24:42]
HELP_STRING :: "Icon: -icon <filename> attaches an ICO file after the executable is written.\n";

// Allocates the plugin and returns it, or null if allocation fails. It sets `init`, `message`, `shutdown` and
// `log_help`, which logs [HELP_STRING].
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:54:38], [@jblow-stream-2025-07-14-compiler-game-programming, 1:25:23], [@jblow-stream-2025-07-14-compiler-game-programming, 1:32:05]
get_plugin :: () -> *C.Metaprogram_Plugin {
    state := B.New(Plugin_State);
    if !state return null;

    state.api.init = read_options;
    state.api.message = message;
    state.api.shutdown = release_plugin;
    state.api.log_help = (p: *C.Metaprogram_Plugin) {
        B.log("%", HELP_STRING);
    };

    return *state.api;
}

// After the executable is written (`POST_WRITE_EXECUTABLE`), sets its icon to the file given by `-icon`. Logs
// a message instead when no icon was given, and logs an error if setting it fails.
//
// Other messages are ignored.
// Sources: [@yanchith/editor, build.jai:169]
message :: (p: *C.Metaprogram_Plugin, message: *C.Message) {
    if message.kind != .PHASE return;

    phase := cast(*C.Message_Phase) message;
    if phase.phase != .POST_WRITE_EXECUTABLE return;

    state := cast(*Plugin_State) p;
    if state.filename.count == 0 {
        B.log("Icon: no -icon file was supplied");
        return;
    }

    // The phase message names the file as written: output_path and name already joined.
    filename := phase.executable_name;

    #if OS == .WINDOWS && BUILD_OS == .WINDOWS {
        if os_target_of(message.workspace) == .WINDOWS {
            if !Resources.set_icon_by_filename(filename, state.filename) B.log_error("Icon: failed to set ICO on '%'", filename);
            return;
        }
    }

    B.log("Icon: setting executable icons requires a Windows compiler host and target (%)", os_target_of(message.workspace));
}

#scope_file
B :: #import "Basic";

os_target_of :: (w: Workspace) -> Operating_System_Tag {
    options := C.get_build_options(w);
    defer B.array_free(options.import_path);

    return options.os_target;
}

C :: #import "Compiler";

Plugin_State :: struct {
    api: C.Metaprogram_Plugin;
    filename: string;
}

// Reads `-icon <filename>` from `options` and returns true. A repeated `-icon` replaces the earlier one.
//
// Returns false, after logging, for any other option or an `-icon` with no filename. The filename is not
// copied, so `options` must outlive the build.
read_options :: (p: *C.Metaprogram_Plugin, options: [] string) -> bool {
    state := cast(*Plugin_State) p;
    state.filename = "";
    index: s64;
    while index < options.count {
        option := options[index];
        if option != "-icon" {
            B.log_error("Unknown Icon option '%'", option);
            return false;
        }

        if index + 1 >= options.count {
            B.log_error("Icon -icon requires a filename");
            return false;
        }

        state.filename = options[index + 1];
        index += 2;
    }

    return true;
}

// Frees the plugin.
release_plugin :: (p: *C.Metaprogram_Plugin) {
    B.free(p);
}
