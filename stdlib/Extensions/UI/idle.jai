// How long an idle program may sleep. Every system uses it, though only the desktop loop of `run_app` sleeps on it.

// The pointer is read, not announced, so an idle program looks at it this often while it is over a window or a button is
// held, and this often otherwise to notice it coming back.
POINTER_NEAR_SECONDS :: 0.016;
POINTER_FAR_SECONDS :: 0.05;

// Where the system announces the pointer, an idle program still looks up this often, for what has no event (a monitor change).
IDLE_CHECK_SECONDS :: 0.5;

// How long an idle program may sleep: until the earliest timer of any window, or the next look at the pointer.
//
// - owner: the first window's UI.
// - now: the clock `ui.now` follows.
//
// ```jai
// ui := headless();
// defer free(*ui);
// mount(*ui, *ui, (u: *UI_State) {
//     after(0.01, handler(u, (u: *UI_State) {}));
// });
// assert(idle_wait_seconds(*ui, 0) <= 0.01 + 0.000001);
// ```
idle_wait_seconds :: (owner: *UI_State, now: float64) -> float64 {
    wait: float64 = IDLE_CHECK_SECONDS;

    if !owner.windows.count return min(POINTER_FAR_SECONDS, timer_wait(owner, now));

    for win: owner.windows {
        if win.closing continue;

        wait = min(wait, pointer_wait(win.pointer_events, win.pointer_inside || win.ui.input.mouse_down));
        wait = min(wait, timer_wait(win.ui, now));
    }

    return wait;
}

// How long a window lets an idle program sleep for the pointer's sake: not at all where the system announces the pointer,
// else the time to the next look at it.
//
// ```jai
// assert(pointer_wait(true, true) == IDLE_CHECK_SECONDS);
// assert(pointer_wait(false, true) == POINTER_NEAR_SECONDS);
// assert(pointer_wait(false, false) == POINTER_FAR_SECONDS);
// ```
pointer_wait :: (announced: bool, near: bool) -> float64 {
    if announced return IDLE_CHECK_SECONDS;
    if near return POINTER_NEAR_SECONDS;

    return POINTER_FAR_SECONDS;
}

#scope_module

timer_wait :: (ui: *UI_State, now: float64) -> float64 {
    due := next_wake(ui);
    if due <= 0 return IDLE_CHECK_SECONDS;

    return max(due - now, 0.001);
}
