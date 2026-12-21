// These tests use native windows or worker threads, which wasm cannot provide.
#if OS == .MACOS || OS == .WINDOWS || OS == .LINUX {
    #import "Input";
    #import "Extensions/Desktop";
    #import "Extensions/UI";
    #import "Extensions/Testing";

    menu_click_queues_exactly_one_primary_shortcut :: (t: *Test) {
        ui := headless();

        defer free(*ui);
        items := Menu_Item.[.{ menu = "File", title = "Save As", action = 2, key = #char "S", shift = true }];

        send_menu_action(*ui, items, 2);
        expect_equal(ui.input.events.count, 1);
        event := ui.input.events[0];

        expect(event.kind == .KEY);
        expect(event.key == cast(Key_Code) #char "S");
        expect(primary_held(event.mods) && event.mods.shift);
        send_menu_action(*ui, items, 999);
        expect_equal(ui.input.events.count, 1);
    } @test

    menu_without_shortcut_queues_a_command :: (t: *Test) {
        ui := headless();

        defer free(*ui);
        items := Menu_Item.[.{ menu = "Tools", title = "Run", action = 42 }];

        send_menu_action(*ui, items, 42);
        expect_equal(ui.input.events.count, 1);
        expect(ui.input.events[0].kind == .COMMAND);
        expect_equal(ui.input.events[0].action, 42);
    } @test

    Command_Receiver :: struct {
        received: u16;
        calls: int;
    }

    command_reaches_the_key_handler_once :: (t: *Test) {
        ui := headless();

        defer free(*ui);
        receiver: Command_Receiver;

        ui.on_key = .{ (data: *void, ui: *UI_State, event: Input_Event) -> bool {
            receiver := cast(*Command_Receiver) data;

            if event.kind != .COMMAND return false;

            receiver.received = event.action;
            receiver.calls += 1;

            return true;
        }, *receiver };

        send_command(*ui, 42);
        frame(*ui);
        frame(*ui);
        expect_equal(receiver.received, 42);
        expect_equal(receiver.calls, 1);
    } @test

    command_reaches_the_focused_node :: (t: *Test) {
        ui := headless();

        defer free(*ui);
        receiver: Command_Receiver;

        mount(*ui, *receiver, (r: *Command_Receiver) {
            node := widget(.LEAF, .CUSTOM, .{ width = 20, height = 20 });
            node.focusable = true;
            node.on_input = .{ (data: *void, ui: *UI_State, node: *Node, event: Input_Event) {
                receiver := cast(*Command_Receiver) data;

                if event.kind == .COMMAND {
                    receiver.received = event.action;
                    receiver.calls += 1;
                }
            }, r };
        });
        frame(*ui);
        send_command(*ui, 7);
        frame(*ui);
        expect_equal(receiver.calls, 0); // nothing is focused

        focus_node(*ui, find_role(*ui, .CUSTOM));
        send_command(*ui, 7);
        frame(*ui);
        expect_equal(receiver.received, 7);
        expect_equal(receiver.calls, 1);
    } @test
}
