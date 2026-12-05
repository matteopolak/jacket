// Frees the index arrays of `help`. The records and strings belong to the file bytes, which the caller frees.
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors-rau24i4w0v4, 1:31:27]
deinit :: (using help: *Codex_Help) {
    assert(help != null);
    // Index arrays belong to the helper; records and strings belong to memory.
    if help.modules.data free(help.modules.data);
    if help.files.data free(help.files.data);
    if help.procedures.data free(help.procedures.data);

    help.* = .{};
}

#scope_file
#import "Basic";
