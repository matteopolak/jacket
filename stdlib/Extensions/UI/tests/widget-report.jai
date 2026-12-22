// test: serial
// Ours: the widget report that `JAI_UI_REPORT` turns on: what can be clicked and focused, where a click reaches it.
#if OS != .WASM {
    #import "Basic";
    #import "File";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    Json :: #import "Extensions/Json";

    #if OS == .WINDOWS {
        crt :: #system_library "ucrtbase";
        _putenv_s :: (name: *u8, value: *u8) -> s32 #foreign crt;

        set_variable :: (name: string, value: string) {
            _putenv_s(temp_c_string(name), temp_c_string(value));
        }
    } else {
        libc :: #library,system "libc";
        setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign libc;

        set_variable :: (name: string, value: string) {
            setenv(temp_c_string(name), temp_c_string(value), 1);
        }
    }

    Widget :: struct @json(default) {
        id: string;
        kind: string;
        label: string;
        rect: [] int;
        point: [] int;
        state: string;
        flags: [] string;
    }

    Window_Entry :: struct @json(default) {
        handle: int;
        width: int;
        height: int;
        focus: string;
        widgets: [] Widget;
    }

    Report :: struct @json(default) {
        version: int;
        events: int;
        windows: [] Window_Entry;
    }

    REPORT :: "widget-report.json";

    read_report :: () -> Report {
        text, ok := read_entire_file(REPORT);

        expect(ok);
        defer free(text.data);

        report, error := Json.from_json(Report, text,, temp);

        expect(error.kind == .NONE);

        return report;
    }

    widget_named :: (report: Report, label: string) -> Widget {
        for window: report.windows for window.widgets if it.label == label return it;

        expect(false);
        return .{};
    }

    has_flag :: (widget: Widget, flag: string) -> bool {
        for widget.flags if it == flag return true;

        return false;
    }

    App :: struct {
        clicks: int;
        name: Text_Edit;
        popup: Popup;
    }

    build_app :: (app: *App) {
        for column(.{ gap = 4, padding = 8 }) {
            button("Add", .{ on_click = handler(app, (app: *App) {
                app.clicks += 1;
            }) });
            button("Off", .{ enabled = false });
            text_field(*app.name, .{ placeholder = "Name" });
            label("Just words");

            for row(.{ gap = 4 }) {
                button("Twin", .{});
                button("Twin", .{});
            }

            for scroll(.{ height = 40 }) {
                for 0..9 button(tprint("Row %", it), .{});
            }
        }
    }

    report_lists_what_can_be_used :: () {
        set_variable("JAI_UI_REPORT", REPORT);
        defer set_variable("JAI_UI_REPORT", "");
        defer file_delete(REPORT);

        app: App;
        app.name.single_line = true;
        ui := headless(.{ width = 300, height = 300 });

        defer free(*app.name);
        defer free(*ui);

        mount(*ui, *app, build_app);
        frame(*ui);

        report := read_report();

        expect_equal(report.version, 1);
        expect_equal(report.windows.count, 1);
        expect_equal(report.windows[0].width, 300);

        add := widget_named(report, "Add");

        expect_equal(add.kind, "BUTTON");
        expect_equal(add.state, "visible");
        expect(has_flag(add, "press") && has_flag(add, "focus"));
        expect(!has_flag(add, "disabled"));

        off := widget_named(report, "Off");

        expect(has_flag(off, "disabled") && !has_flag(off, "press"));

        field: Widget;
        for report.windows[0].widgets if it.kind == "TEXT_FIELD" field = it;

        expect(has_flag(field, "text"));

        for report.windows[0].widgets expect(it.label != "Just words");

        // Two widgets of one name have ids of their own.
        twins: [..] string;
        twins.allocator = temp;
        for report.windows[0].widgets if it.label == "Twin" array_add(*twins, it.id);

        expect_equal(twins.count, 2);
        expect(twins[0] != twins[1]);

        // A row scrolled out of view is listed, and says so.
        expect_equal(widget_named(report, "Row 9").state, "clipped");
        expect_equal(widget_named(report, "Row 9").point[0], -1);

        // A click at the reported point reaches the widget, and the report says the input was applied.
        click_at(*ui, cast(float) add.point[0], cast(float) add.point[1]);
        frame(*ui);
        frame(*ui);
        expect_equal(app.clicks, 1);

        after_click := read_report();

        // The second report replaced the first one's file, on every system.
        expect(after_click.events > report.events);
        expect_equal(after_click.windows[0].focus, add.id);

        // Behind an open popup nothing but the popup takes a click.
        app.popup = popup(*ui, .{ 0, 200, 10, 10 }, *app, (app: *App) {
            button("Inside", .{});
        });

        for 1..4 {
            ui.now += 1;
            frame(*ui);
        }

        with_popup := read_report();

        expect_equal(widget_named(with_popup, "Inside").state, "visible");
        expect_equal(widget_named(with_popup, "Add").state, "covered");
    } @test

    // A hover that never finishes, as the clock stands still: the UI has something to do on every frame.
    a_program_that_never_settles_is_still_reported :: () {
        set_variable("JAI_UI_REPORT", REPORT);
        defer set_variable("JAI_UI_REPORT", "");
        defer file_delete(REPORT);

        app: App;
        ui := headless(.{ width = 300, height = 300, animate = true });

        defer free(*app.name);
        defer free(*ui);

        mount(*ui, *app, build_app);
        frame(*ui);

        before := read_report();
        add := widget_named(before, "Add");

        send_mouse_move(*ui, cast(float) add.point[0], cast(float) add.point[1]);

        for 1..8 frame(*ui);

        expect(animating(*ui));
        expect(read_report().events > before.events);
    } @test

    without_the_variable_nothing_is_written :: () {
        set_variable("JAI_UI_REPORT", "");

        app: App;
        ui := headless(.{ width = 300, height = 300 });

        defer free(*app.name);
        defer free(*ui);

        mount(*ui, *app, build_app);
        frame(*ui);

        _, found := read_entire_file(REPORT, log_errors = false);

        expect(!found);
    } @test
}
