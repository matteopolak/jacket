// A controller's state in the engine's input: its buttons are keys, its sticks and triggers are
// values, and it lets everything go when it is unplugged.
#import "Basic";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

Engine :: #import,dir "../modules/Engine";

pad_buttons_are_keys :: (t: *Test) {
    input: Engine.Input_State;

    defer free(*input);
    bind(*input, "jump", .SPACE, .PAD_A);

    reading: Pad_Reading;

    reading.buttons = pad_button(.PAD_A) | pad_button(.PAD_START);
    pad_report(*input, reading);
    assert(input.pad.connected);
    assert(key_pressed(*input, .PAD_A) && action_pressed(*input, "jump"));
    assert(key_down(*input, .PAD_START) && !key_down(*input, .PAD_B));

    end_frame(*input);
    pad_report(*input, reading);
    assert(key_down(*input, .PAD_A) && !key_pressed(*input, .PAD_A));

    reading.buttons = 0;
    pad_report(*input, reading);
    assert(key_released(*input, .PAD_A) && !key_down(*input, .PAD_A));
} @test

sticks_have_a_dead_zone_and_triggers_press :: (t: *Test) {
    input: Engine.Input_State;

    reading: Pad_Reading;

    reading.left_stick = .{ 0.1, -0.05 }; // a worn stick at rest
    reading.right_stick = .{ 0, 1 };
    reading.right_trigger = 0.9;
    pad_report(*input, reading);
    assert(input.pad.left_stick.x == 0 && input.pad.left_stick.y == 0);
    assert(input.pad.right_stick.y == 1);
    assert(input.pad.right_trigger == 0.9 && key_down(*input, .PAD_RIGHT_TRIGGER));
    assert(!key_down(*input, .PAD_LEFT_TRIGGER));

    // The left stick moves like WASD, which never gets longer than a key does.
    reading.left_stick = .{ 0, 1 };
    pad_report(*input, reading);
    assert(wasd(*input).y == 1);
    key_event(*input, .W, true);
    assert(wasd(*input).y == 1);
} @test

an_unplugged_pad_lets_go :: (t: *Test) {
    input: Engine.Input_State;

    reading: Pad_Reading;

    reading.buttons = pad_button(.PAD_X);
    reading.left_stick = .{ 1, 0 };
    reading.left_trigger = 1;
    pad_report(*input, reading);
    end_frame(*input);

    pad_disconnected(*input);
    assert(!input.pad.connected);
    assert(input.pad.left_stick.x == 0 && input.pad.left_trigger == 0);
    assert(key_released(*input, .PAD_X) && !key_down(*input, .PAD_X) && !key_down(*input, .PAD_LEFT_TRIGGER));
} @test

a_game_without_a_window_has_no_rumble :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    assert(!rumble(game, 1, 1, 0.1));
} @test
