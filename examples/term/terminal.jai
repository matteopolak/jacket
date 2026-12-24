// The terminal program: a title and a `terminal_view` of a shell session.
Term :: #import "Extensions/Terminal";

App :: struct {
    session: Term.Session;
    view: *Node;
}

build_terminal :: (app: *App) {
    for column(.{ grow = 1, background = theme().panel }) {
        title := label("", .{ padding = 4 });

        app.view = terminal_view(*app.session, .{ font_size = 15, on_exit = handler(app, (app: *App) {
            current_ui().quit = true;
        }) });

        // Bound after the view exists, so that the title follows what the shell changes.
        bind(title, app, (app: *App, node: *Node) {
            get(terminal_version(app.view));
            set_text(node, ifx app.session.grid.title.count then app.session.grid.title else "Jacket terminal");
        });
    }
}
