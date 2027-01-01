// The Jacket text editor. `jaic examples/editor/main.jai -interp -- [folder or file]` opens it on
// a folder (the current one by default) or on a file's folder with the file open. See
// examples/editor/README.md.

#load "smoke-session.jai";
Args :: #import "Extensions/Args";

Cli :: struct {
    target: string = "."; @Arg(positional)
    smoke: bool;
}

HELP :: Args.Help(Cli).{
    about = "Jacket editor with jailsp language features. Set JAI_EDITOR_SERVER to a server path or off.",
    target = "Folder or file to open (default: current directory)",
    smoke = "Run the non-interactive headless editor and live LSP checks",
};

main :: () {
    cli, _ := Args.parse(Cli, HELP);
    if cli.smoke {
        run_smoke(environment_variable("EDITOR_SMOKE_GPU") == "1" || needs_declared("gpu"));
        return;
    }

    target := absolute_path(cli.target);
    root := target;
    file := "";

    is_dir, ok := is_directory(target);

    if ok && !is_dir {
        file = target;
        root = parent_directory(target);
    } else if !ok {
        print("%: no such file or folder\n", target);
        exit(1);
    }

    root = absolute_path(root);

    ui: UI_State;
    ed: Editor;

    open_editor(*ed, *ui, root, file);

    // The widgets point at the editor's documents, so the UI goes first.
    defer close_editor(*ed);
    defer free(*ui);

    set_close_handler(*ui, MAIN_WINDOW, close_handler(*ed, (ed: *Editor, owner: *UI_State, window: Window_Id) -> bool {
        return may_close_window(ed);
    }));

    ran := run_app(.{ title = "Jacket editor", width = 1280, height = 800, title_bar = .INTEGRATED }, *ed, build, *ui);

    save_layout(*ed);

    if !ran exit(1);
}
