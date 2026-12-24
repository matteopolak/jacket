// SDL's Windows headers make the two thread calls macros that hand SDL the C runtime's thread procedures, so that a
// thread SDL starts has the program's runtime state. These are those macros.

// Create a new thread with a default stack size.
//
// - fn: the procedure the new thread runs. It gets `data` and gives the thread's result.
// - name: the name of the thread.
// - data: a pointer that is passed to `fn`.
//
// Returns the new thread, or `null` if it could not be created; [SDL_GetError] says why.
//
// ```jai,no_run,skip_on(wasm, android, ios)
// square :: (data: *void) -> s32 #c_call {
//     n := (cast(*s32) data).*;
//     return n * n;
// }
//
// n: s32 = 7;
// result: s32;
// SDL_WaitThread(SDL_CreateThread(square, "square", *n), *result);
// assert(result == 49);
// ```
//
// See also: [SDL_CreateThreadWithStackSize], [SDL_WaitThread]
// Sources: [@spec-sdl-sdl2-thread-h, SDL_CreateThread]
SDL_CreateThread :: (fn: SDL_ThreadFunction, name: *u8, data: *void) -> *SDL_Thread #c_call {
    return Declarations.SDL_CreateThread(fn, name, data, xx Crt._beginthreadex, xx Crt._endthreadex);
}

// Create a new thread with a stack of `stacksize` bytes.
//
// - fn: the procedure the new thread runs. It gets `data` and gives the thread's result.
// - name: the name of the thread.
// - stacksize: the size of the new thread's stack in bytes; 0 takes the system's default.
// - data: a pointer that is passed to `fn`.
//
// Returns the new thread, or `null` if it could not be created; [SDL_GetError] says why.
//
// ```jai,no_run,skip_on(wasm, android, ios)
// square :: (data: *void) -> s32 #c_call {
//     n := (cast(*s32) data).*;
//     return n * n;
// }
//
// n: s32 = 7;
// result: s32;
// SDL_WaitThread(SDL_CreateThreadWithStackSize(square, "square", 256 * 1024, *n), *result);
// assert(result == 49);
// ```
//
// See also: [SDL_CreateThread], [SDL_WaitThread]
// Sources: [@spec-sdl-sdl2-thread-h, SDL_CreateThreadWithStackSize]
SDL_CreateThreadWithStackSize :: (fn: SDL_ThreadFunction, name: *u8, stacksize: u64, data: *void) -> *SDL_Thread #c_call {
    return Declarations.SDL_CreateThreadWithStackSize(fn, name, stacksize, data, xx Crt._beginthreadex, xx Crt._endthreadex);
}

#scope_file
Crt :: #import "internal/bindings/c-runtime-windows";
