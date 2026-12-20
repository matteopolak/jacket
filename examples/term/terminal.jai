// The terminal program: a title and a `terminal_view` of a shell session.
Term :: #import "Extensions/Terminal";

App :: struct {
    session: Term.Session;
    view: *Node;
}

build_terminal :: (app: *App) {
    for column(.{ grow = 1, background = rgb(22, 26, 34) }) {
        label(app, (app: *App) -> string {
            if app.view get(terminal_version(app.view));

            return ifx app.session.grid.title.count then app.session.grid.title else "Jacket terminal";
        }, .{ padding = 4 });

        app.view = terminal_view(*app.session, .{ font_size = 15, on_exit = handler(app, (app: *App) {
            current_ui().quit = true;
        }) });
    }
}
