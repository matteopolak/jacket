// The system's first game controller, read through SDL2's controller API, which knows the layout of
// the Steam Deck's virtual pad and of most others. SDL2 is loaded while the program runs, so a game
// needs it only where a controller is read, and only on Linux so far. A window's game has one
// already; a headless one asks with `attach_gamepad`.

// Reads the system's first controller into `game.input` from the next `platform_frame` on, and picks
// up one that is plugged in later. Returns false, with a warning logged, when controllers cannot be
// read here.
//
// ```jai,no_run
// game := create_game(.{ window = false });
// if attach_gamepad(game) log("% controller", ifx game.input.pad.connected then "a" else "no");
// ```
attach_gamepad :: (game: *Game) -> bool {
    #if OS == .LINUX {
        if find_service(game, GAMEPAD_SERVICE) return true;

        device := open_gamepad();
        if !device return false;

        add_service(game, GAMEPAD_SERVICE, device, close_gamepad);

        return true;
    } else {
        log("gamepad: controllers are only read on Linux so far", level = .WARNING);

        return false;
    }
}

// Runs the controller's two rumble motors, each from 0 to 1, for `seconds`. Returns false when there
// is no controller or it cannot rumble.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// assert(!rumble(game, 1, 1, 0.2)); // no controller attached
// ```
rumble :: (game: *Game, low_frequency: float, high_frequency: float, seconds: float) -> bool {
    #if OS == .LINUX {
        device := cast(*Gamepad_Device) find_service(game, GAMEPAD_SERVICE);
        if !device || !device.controller return false;

        low := cast(u16) (clamp(low_frequency, 0, 1) * 0xffff);
        high := cast(u16) (clamp(high_frequency, 0, 1) * 0xffff);
        milliseconds := cast(u32) (max(seconds, 0) * 1000);

        return device.sdl.SDL_GameControllerRumble(device.controller, low, high, milliseconds) == 0;
    } else {
        return false;
    }
}

#scope_module

GAMEPAD_SERVICE :: "gamepad";

// Reads the attached controller, if `attach_gamepad` gave the game one.
poll_gamepad :: (game: *Game) {
    #if OS == .LINUX {
        device := cast(*Gamepad_Device) find_service(game, GAMEPAD_SERVICE);
        if !device return;

        sdl := *device.sdl;

        // Also finds controllers that were plugged in or pulled out.
        sdl.SDL_GameControllerUpdate();

        if device.controller && sdl.SDL_GameControllerGetAttached(device.controller) == SDL.SDL_FALSE {
            sdl.SDL_GameControllerClose(device.controller);
            device.controller = null;
            pad_disconnected(*game.input);
        }

        if !device.controller {
            for 0..sdl.SDL_NumJoysticks() - 1 {
                if sdl.SDL_IsGameController(cast(s32) it) == SDL.SDL_FALSE continue;

                device.controller = sdl.SDL_GameControllerOpen(cast(s32) it);
                if device.controller break;
            }
        }

        if !device.controller return;

        reading: Pad_Reading;

        // Like the keyboard, a controller does nothing to a game that is not in front.
        if game.input.has_focus {
            // SDL numbers its buttons in the order of `PAD_A` to `PAD_RIGHT`.
            for 0..cast(int) (Key.PAD_RIGHT - Key.PAD_A) {
                if sdl.SDL_GameControllerGetButton(device.controller, cast(SDL.SDL_GameControllerButton) it) {
                    reading.buttons |= pad_button(cast(Key) (cast(int) Key.PAD_A + it));
                }
            }

            // Sticks and triggers in SDL's axis order; its sticks point down for positive y.
            reading.left_stick = .{ read_axis(device, 0), -read_axis(device, 1) };
            reading.right_stick = .{ read_axis(device, 2), -read_axis(device, 3) };
            reading.left_trigger = max(read_axis(device, 4), 0);
            reading.right_trigger = max(read_axis(device, 5), 0);
        }

        pad_report(*game.input, reading);
    }
}

#scope_file

#if OS == .LINUX {
    SDL :: #import "SDL";
    Posix :: #import "POSIX";

    SDL_LIBRARY :: "libSDL2-2.0.so.0";

    // The functions looked up in the library, each named and typed as SDL declares it.
    Sdl_Api :: struct {
        SDL_SetHint: type_of(SDL.SDL_SetHint);
        SDL_SetMainReady: type_of(SDL.SDL_SetMainReady);
        SDL_InitSubSystem: type_of(SDL.SDL_InitSubSystem);
        SDL_QuitSubSystem: type_of(SDL.SDL_QuitSubSystem);
        SDL_GetError: type_of(SDL.SDL_GetError);
        SDL_NumJoysticks: type_of(SDL.SDL_NumJoysticks);
        SDL_IsGameController: type_of(SDL.SDL_IsGameController);
        SDL_GameControllerOpen: type_of(SDL.SDL_GameControllerOpen);
        SDL_GameControllerClose: type_of(SDL.SDL_GameControllerClose);
        SDL_GameControllerGetAttached: type_of(SDL.SDL_GameControllerGetAttached);
        SDL_GameControllerUpdate: type_of(SDL.SDL_GameControllerUpdate);
        SDL_GameControllerGetButton: type_of(SDL.SDL_GameControllerGetButton);
        SDL_GameControllerGetAxis: type_of(SDL.SDL_GameControllerGetAxis);
        SDL_GameControllerRumble: type_of(SDL.SDL_GameControllerRumble);
        SDL_GameControllerEventState: type_of(SDL.SDL_GameControllerEventState);
        SDL_JoystickEventState: type_of(SDL.SDL_JoystickEventState);
    }

    Gamepad_Device :: struct {
        library: *void;
        sdl: Sdl_Api;
        controller: *SDL.SDL_GameController;
    }

    open_gamepad :: () -> *Gamepad_Device {
        library := Posix.dlopen(SDL_LIBRARY, Posix.RTLD_NOW);

        if !library {
            log("gamepad: % is missing, so controllers are ignored; install SDL2 (on Debian and Ubuntu, the libsdl2-2.0-0 package)", SDL_LIBRARY, level = .WARNING);

            return null;
        }

        device := New(Gamepad_Device);
        device.library = library;

        table := type_info(Sdl_Api);

        for table.members {
            address := Posix.dlsym(library, temp_c_string(it.name));

            if !address {
                log("gamepad: % has no %, so controllers are ignored; install a newer SDL2", SDL_LIBRARY, it.name, level = .WARNING);
                Posix.dlclose(library);
                Basic.free(device);

                return null;
            }

            (cast(**void) (cast(*u8) *device.sdl + it.offset_in_bytes)).* = address;
        }

        sdl := *device.sdl;

        // SDL would otherwise catch SIGINT and SIGTERM and wait for the program to read its events.
        sdl.SDL_SetHint(SDL.SDL_HINT_NO_SIGNAL_HANDLERS, "1");
        sdl.SDL_SetMainReady();

        if sdl.SDL_InitSubSystem(SDL.SDL_INIT_GAMECONTROLLER) != 0 {
            log("gamepad: SDL2 could not start, so controllers are ignored: %", to_string(sdl.SDL_GetError()), level = .WARNING);
            Posix.dlclose(library);
            Basic.free(device);

            return null;
        }

        // The state is polled: nothing reads SDL's event queue, so keep it empty.
        sdl.SDL_GameControllerEventState(0);
        sdl.SDL_JoystickEventState(0);

        return device;
    }

    // An axis as -1 to 1.
    read_axis :: (device: *Gamepad_Device, axis: int) -> float {
        value := device.sdl.SDL_GameControllerGetAxis(device.controller, cast(SDL.SDL_GameControllerAxis) axis);

        return max(cast(float) value / 32767, -1);
    }

    close_gamepad :: (game: *Game, data: *void) {
        device := cast(*Gamepad_Device) data;

        if device.controller device.sdl.SDL_GameControllerClose(device.controller);

        device.sdl.SDL_QuitSubSystem(SDL.SDL_INIT_GAMECONTROLLER);
        Posix.dlclose(device.library);
        Basic.free(device);
    }
}
