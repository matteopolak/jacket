// The root of a hot-reload library of editor plugins: what `hot_build.jai` compiles the project's `editor/` folder with.
// Plugins see what this file imports, as scripts do in a game's `main.jai`, and reach the editor through `Ed`
// (`Ed.Editor`, `Ed.select_entities`, ...) and the UI library through `UI` (`UI.label`, `UI.button`, ...). The program the library joins is the editor, which
// calls `jacket_hot_attach` when it loads the library.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
// jailint: allow(unused_import) the plugins use it
UI :: #import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
Ed :: #import,dir "../editor";

// What `reload_library` calls: joins this library to the editor and registers its plugins. Refuses a library built from
// other editor sources than the running editor, which would read its fields at the wrong places.
#program_export "jacket_hot_attach"
jacket_hot_attach :: (link: *Hot_Link) -> bool #c_call {
    // The library runs on its own context with the program's memory: what it allocates is the program's.
    new_context: #Context;
    new_context.allocator = link.allocator;
    new_context.temporary_storage = link.temporary_storage;

    push_context new_context {
        if !Ed.plugin_compatible(cast(*Ed.Editor) find_service(link.game, "editor")) return false;

        return hot_attach(link, register_all);
    }
}

// The plugins `register_editor_plugins` writes.
register_all :: (game: *Game) {
    register_editor_plugins(cast(*Ed.Editor) find_service(game, "editor"));
}
