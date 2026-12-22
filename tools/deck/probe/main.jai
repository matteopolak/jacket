// What `tools/deck/run.py` runs under gamescope inside the Steam runtime to see what a game sees. It
// plugs in a virtual controller through SDL (the layer above uinput), presses it, pulls it out and
// says whether the engine noticed, then reports each change of the view's size and of focus until
// the window is closed.
#import "Basic";
#import "Extensions/Linear";
#import,dir "../../../examples/engine/modules/Engine";

SDL :: #import "SDL"; // for its types: the functions are looked up, as the engine does
Posix :: #import "POSIX";

main :: () {
    if !run_game(.{ title = "Deck probe" }, (game: *Game) {
        spawn_camera(game, .{ 0, 2.5, 6 }, look_at = .{ 0, 0.5, 0 });
        spawn_sun(game);
        spawn_shape(game, .PLANE, color = .{ 0.35, 0.4, 0.35, 1 });
        spawn_shape(game, .BOX, .{ 0, 0.5, 0 }, color = .{ 0.85, 0.2, 0.2, 1 });
        label = spawn_text(game, "Deck probe: waiting for the controller", .{ 16, 16, 0 });
        add_system(game, "probe", .UPDATE, probe);
    }) exit(1);

    exit(exit_code);
}

#scope_file

label: Entity;
exit_code: s32;
frame: int;
view: Vec2;
focused := true;

attach: type_of(SDL.SDL_JoystickAttachVirtualEx);
detach: type_of(SDL.SDL_JoystickDetachVirtual);
open: type_of(SDL.SDL_JoystickOpen);
close_joystick: type_of(SDL.SDL_JoystickClose);
set_button: type_of(SDL.SDL_JoystickSetVirtualButton);
set_axis: type_of(SDL.SDL_JoystickSetVirtualAxis);

pad_index: s32;
pad: *SDL.SDL_Joystick;
rumbled: bool;

probe :: (game: *Game) {
    if game.view_size.x != view.x || game.view_size.y != view.y {
        view = game.view_size;
        print("probe: view %x%\n", cast(int) view.x, cast(int) view.y);
    }

    if game.input.has_focus != focused {
        focused = game.input.has_focus;
        print("probe: focus %\n", ifx focused then "gained" else "lost");
    }

    frame += 1;

    // A frame passes between each step: the engine reads the controller before it runs systems.
    if frame == {
        case 30;
            if !plug_in() fail(game, "SDL could not plug in a virtual controller");

        case 40;
            check(game, game.input.pad.connected, "the controller did not connect");
            set_button(pad, 0, 1); // A
            set_axis(pad, 0, 32767); // the left stick all the way right
            set_axis(pad, 5, 32767); // the right trigger

        case 45;
            check(game, key_down(*game.input, .PAD_A), "button A did not arrive");
            check(game, game.input.pad.left_stick.x == 1, "the left stick did not arrive");
            check(game, game.input.pad.right_trigger == 1, "the right trigger did not arrive");
            // The motors are what is checked: the runtime's SDL2 is sdl2-compat, which reads a virtual
            // pad's answer as SDL3's bool and so reports failure for one written for SDL2.
            rumble(game, 1, 1, 0.1);
            check(game, rumbled, "rumble did not reach the controller");
            close_joystick(pad);
            detach(pad_index);

        case 50;
            check(game, !game.input.pad.connected && !key_down(*game.input, .PAD_A), "the controller did not disconnect");

            if !exit_code {
                print("probe: controller ok\n");
                get(*game.world, label, Text).text = "Deck probe: controller ok";
            }
    }
}

check :: (game: *Game, ok: bool, what: string) {
    if !ok && !exit_code fail(game, what);
}

fail :: (game: *Game, what: string) {
    print("probe: FAILED: %\n", what);
    exit_code = 1;
    game.quit = true;
}

plug_in :: () -> bool {
    library := Posix.dlopen("libSDL2-2.0.so.0", Posix.RTLD_NOW);
    if !library return false;

    found := look_up(library, *attach, "SDL_JoystickAttachVirtualEx")
        && look_up(library, *detach, "SDL_JoystickDetachVirtual")
        && look_up(library, *open, "SDL_JoystickOpen")
        && look_up(library, *close_joystick, "SDL_JoystickClose")
        && look_up(library, *set_button, "SDL_JoystickSetVirtualButton")
        && look_up(library, *set_axis, "SDL_JoystickSetVirtualAxis");

    if !found return false;

    // The ids of the pad Steam presents to games ("Steam Virtual Gamepad").
    desc: SDL.SDL_VirtualJoystickDesc;
    desc.version = SDL.SDL_VIRTUAL_JOYSTICK_DESC_VERSION;
    desc.type = SDL.SDL_JOYSTICK_TYPE_GAMECONTROLLER;
    desc.naxes = 6;
    desc.nbuttons = 15;
    desc.vendor_id = 0x28de;
    desc.product_id = 0x11ff;
    desc.Rumble = (userdata: *void, low: u16, high: u16) -> s32 #c_call {
        rumbled = true;
        return 0;
    };

    pad_index = attach(*desc);
    if pad_index < 0 return false;

    pad = open(pad_index);
    if !pad return false;

    // At rest a trigger's axis is at its lowest.
    set_axis(pad, 4, -32768);
    set_axis(pad, 5, -32768);

    return true;
}

look_up :: (library: *void, function: *$T, name: string) -> bool {
    address := Posix.dlsym(library, temp_c_string(name));

    (cast(**void) function).* = address;

    return address != null;
}
