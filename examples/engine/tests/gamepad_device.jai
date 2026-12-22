// The engine reading a controller through SDL2: a virtual joystick is plugged in, pressed, rumbled and
// pulled out while a headless game runs.
#import "Basic";
#import "Extensions/Testing";

// `Engine` names the engine module in gamepad.jai.

#if OS == .LINUX {
    SDL :: #import "SDL"; // for its types: the functions are looked up, so the tests need no SDL to build
    Posix :: #import "POSIX";

    Motors :: struct {
        low: u16;
        high: u16;
    }

    a_controller_plugged_in_while_running_reaches_the_game :: (t: *Test) {
        library := Posix.dlopen("libSDL2-2.0.so.0", Posix.RTLD_NOW);
        if !library skip(t, "SDL2 is not installed");

        attach: type_of(SDL.SDL_JoystickAttachVirtualEx);
        detach: type_of(SDL.SDL_JoystickDetachVirtual);
        open: type_of(SDL.SDL_JoystickOpen);
        close: type_of(SDL.SDL_JoystickClose);
        set_button: type_of(SDL.SDL_JoystickSetVirtualButton);
        set_axis: type_of(SDL.SDL_JoystickSetVirtualAxis);

        look_up(library, *attach, "SDL_JoystickAttachVirtualEx");
        look_up(library, *detach, "SDL_JoystickDetachVirtual");
        look_up(library, *open, "SDL_JoystickOpen");
        look_up(library, *close, "SDL_JoystickClose");
        look_up(library, *set_button, "SDL_JoystickSetVirtualButton");
        look_up(library, *set_axis, "SDL_JoystickSetVirtualAxis");

        game := Engine.create_game(.{ window = false, threads = 0 });

        defer Engine.destroy_game(game);
        assert(Engine.attach_gamepad(game));

        Engine.platform_frame(game);
        had_one_already := game.input.pad.connected;
        if had_one_already skip(t, "this machine has a controller plugged in");

        motors: Motors;
        desc: SDL.SDL_VirtualJoystickDesc;
        desc.version = SDL.SDL_VIRTUAL_JOYSTICK_DESC_VERSION;
        desc.type = SDL.SDL_JOYSTICK_TYPE_GAMECONTROLLER;
        desc.naxes = 6;
        desc.nbuttons = 15;
        desc.userdata = *motors;
        desc.Rumble = (userdata: *void, low: u16, high: u16) -> s32 #c_call {
            motors := cast(*Motors) userdata;
            motors.low = low;
            motors.high = high;
            return 0;
        };

        index := attach(*desc);

        assert(index >= 0);
        device := open(index);

        assert(device != null);

        // At rest a trigger's axis is at its lowest.
        set_axis(device, 4, -32768);
        set_axis(device, 5, -32768);
        Engine.platform_frame(game);
        assert(game.input.pad.connected);
        assert(game.input.pad.left_trigger == 0 && !Engine.key_down(*game.input, .PAD_A));

        set_button(device, 0, 1); // A
        set_button(device, 14, 1); // d-pad right
        set_axis(device, 1, -32768); // the left stick all the way up
        set_axis(device, 5, 32767);
        Engine.platform_frame(game);
        assert(Engine.key_pressed(*game.input, .PAD_A) && Engine.key_down(*game.input, .PAD_RIGHT));
        assert(!Engine.key_down(*game.input, .PAD_B));
        assert(game.input.pad.left_stick.y == 1 && game.input.pad.left_stick.x == 0);
        assert(game.input.pad.right_trigger == 1 && Engine.key_down(*game.input, .PAD_RIGHT_TRIGGER));

        // Only what reaches the motors: where SDL2 is sdl2-compat, a virtual pad's answer is read as
        // SDL3's bool, so the result says nothing about the engine.
        Engine.rumble(game, 1, 0.5, 0.1);
        assert(motors.low == 0xffff && motors.high == 0x7fff, "% %", motors.low, motors.high);

        // A game that is not in front hears nothing.
        game.input.has_focus = false;
        Engine.platform_frame(game);
        assert(!Engine.key_down(*game.input, .PAD_A) && game.input.pad.left_stick.y == 0);
        game.input.has_focus = true;
        Engine.platform_frame(game);
        assert(Engine.key_down(*game.input, .PAD_A));

        close(device);
        assert(detach(index) == 0);
        Engine.platform_frame(game);
        assert(!game.input.pad.connected && !Engine.key_down(*game.input, .PAD_A));
        assert(!Engine.rumble(game, 1, 1, 0.1));
    } @test

    #scope_file

    look_up :: (library: *void, function: *$T, name: string) {
        address := Posix.dlsym(library, temp_c_string(name));

        assert(address != null, "SDL2 has no %", name);
        (cast(**void) function).* = address;
    }
}
