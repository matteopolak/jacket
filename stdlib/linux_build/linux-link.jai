#import "Basic";
C :: #import "Compiler";
Link :: #import "internal/linux-build/link-plugin";

// Allocates the plugin and returns it, or null if allocation fails. It sets `before_intercept`, `add_source`,
// `message` and `shutdown`, and no `init` or `finish`.
// Sources: [@valigo-2025-10-22-advanced-jai-metaprogramming, 0:01:40], [@jblow-stream-2025-07-14-compiler-game-programming, 1:04:05], [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:37:15]
get_plugin :: () -> *C.Metaprogram_Plugin {
    state := New(Link.Link_Plugin);
    if !state {
        log_error("linux_build: unable to allocate plugin state.");
        return null;
    }

    state.owner = context.allocator;
    state.base.before_intercept = before_intercept;
    state.base.add_source = add_source;
    state.base.message = Link.message;
    state.base.shutdown = Link.release_plugin;

    return *state.base;
}

// Sets the plugin's workspace to the Linux target with the X64 backend and a custom link command. Leaves
// `flags` unchanged.
// Sources: [@jblow-stream-2025-07-14-compiler-game-programming, 1:04:14], [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:37:15], [@jblow-stream-2023-08-24-chaice-cream-plus-compiler, 0:06:09]
before_intercept :: (p: *C.Metaprogram_Plugin, flags: *C.Intercept_Flags) {
    options := C.get_build_options(p.workspace);

    defer array_free(options.import_path);
    options.os_target = .LINUX;
    options.backend = .X64;
    options.use_custom_link_command = true;
    C.set_build_options(options, p.workspace);
}

// Does nothing.
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 0:35:08], [@jblow-stream-2025-07-14-compiler-game-programming, 1:30:48], [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 2:53:00]
add_source :: (p: *C.Metaprogram_Plugin) {}
