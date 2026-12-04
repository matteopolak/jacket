// A build plugin that sets the icon of a Windows executable after the compiler writes it. Enable it with
// `+Icon -icon app.ico`.
//
// The icon must be an `.ico` file. Setting it needs a Windows compiler host and a Windows target; on any other
// combination the plugin logs that and leaves the executable unchanged.

// Allocates the plugin and returns it, or null if allocation fails. It sets `init`, `message`, `shutdown` and
// `log_help`.
get_plugin :: Impl.get_plugin;
// After the executable is written (`POST_WRITE_EXECUTABLE`), sets its icon to the file given by `-icon`. Logs
// a message instead when no icon was given, and logs an error if setting it fails.
//
// Other messages are ignored.
// Sources: [@code-425, build.jai:169], [@code-313, build.jai:184]
message :: Impl.message;
// Frees the plugin.
shutdown :: Impl.shutdown;
// Reads `-icon <filename>` from `options` and returns true. A repeated `-icon` replaces the earlier one.
//
// Returns false, after logging, for any other option or an `-icon` with no filename. The filename is not
// copied, so `options` must outlive the build.
init :: Impl.init;
// Logs [HELP_STRING].
log_help :: Impl.log_help;
// The text [log_help] prints.
HELP_STRING :: Impl.HELP_STRING;

#scope_file
Impl :: #import "internal/icon-plugin";
