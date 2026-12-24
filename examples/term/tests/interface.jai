// test: skip_on(.WASM, reason = "a terminal needs a pseudoterminal, which wasm does not have")
// The terminal program's window: its title and its view of the session.
#import "Basic";
#import "Extensions/UI";
#import "Extensions/Testing";
#load "../terminal.jai";

#if OS == .MACOS || OS == .LINUX {
    window_shows_the_shell_title_above_the_terminal :: () {
        app: App;

        require(Term.start_session(*app.session, "/bin/sh", "printf '\\033]2;from the shell\\007'", 40, 8));
        defer Term.close_session(*app.session);

        for 0..2999 {
            Term.pump(*app.session);
            if Term.finished(*app.session) break;
            sleep_milliseconds(2);
        }

        require(Term.finished(*app.session));
        ui := headless(.{ width = 500, height = 240 });

        defer free(*ui);
        mount(*ui, *app, build_terminal);
        frame(*ui);
        expect(find_label(*ui, "from the shell") != null);
        expect(find_label(*ui, "terminal") != null);
    } @test

    window_title_follows_the_shell_while_it_is_open :: () {
        app: App;

        require(Term.start_session(*app.session, "/bin/sh", "true", 40, 8));
        defer Term.close_session(*app.session);
        ui := headless(.{ width = 500, height = 240 });

        defer free(*ui);
        mount(*ui, *app, build_terminal);
        frame(*ui);
        Term.feed(*app.session.grid, "\x1b]2;a later title\x07");
        terminal_changed(app.view);
        frame(*ui);
        expect(find_label(*ui, "a later title") != null);
    } @test

    window_has_a_title_before_the_shell_sets_one :: () {
        app: App;

        require(Term.start_session(*app.session, "/bin/sh", "true", 40, 8));
        defer Term.close_session(*app.session);
        ui := headless(.{ width = 500, height = 240 });

        defer free(*ui);
        mount(*ui, *app, build_terminal);
        frame(*ui);
        expect(find_label(*ui, "Jacket terminal") != null);
    } @test
}
