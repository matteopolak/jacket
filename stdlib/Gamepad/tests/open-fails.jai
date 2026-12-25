// test: only(.LINUX) skip_on(.LINUX, mode = .INTERP, reason = "a program cannot replace a C function in the interpreter")
// Ours: SDL can list a controller it cannot open, such as one whose device file the user may not read. It counts as
// absent, and the next one is used. The program's own `SDL_GameControllerOpen` stands in for the library's.
#import "Basic";
G :: #import "Gamepad";
I :: #import "Input";
SDL :: #import "SDL";

// The controllers before this index cannot be opened. None at first: other tests may share the program.
failing: s32;

SDL_GameControllerOpen :: (index: s32) -> *SDL.SDL_GameController #program_export #c_call {
    if index < failing return null;

    NEXT :: 0xffff_ffff_ffff_ffff;
    open := cast(#type (index: s32) -> *SDL.SDL_GameController #c_call) dlsym(cast(*void) NEXT, "SDL_GameControllerOpen");

    return open(index);
}

main :: () {
    G.init_gamepad();
    for 0..1 assert(attach_virtual(1, 6, 15, 0) == cast(s32) it);

    failing = 2;
    G.update_gamepad();
    assert(!G.gamepad.connected);
    failing = 1;
    G.update_gamepad();
    assert(G.gamepad.connected);

    // The frame's events outlive the allocator of whoever asks for them first.
    G.gamepad.generate_events = true;
    device := SDL.SDL_JoystickOpen(1);

    assert(set_button(device, 0, 1) == 0);

    {
        push_allocator(temp);
        G.update_gamepad();
    }

    assert(I.events_this_frame.count == 1 && I.events_this_frame.allocator.proc == context.default_allocator.proc);
    print("ok\n");
}

#scope_file
libc :: #system_library "libc";
dlsym :: (handle: *void, name: *u8) -> *void #foreign libc;
library :: #library,system "SDL2";
attach_virtual :: (type: s32, axes: s32, buttons: s32, hats: s32) -> s32 #foreign library "SDL_JoystickAttachVirtual";
set_button :: (device: *SDL.SDL_Joystick, button: s32, value: u8) -> s32 #foreign library "SDL_JoystickSetVirtualButton";

//= stdout
//| ok
