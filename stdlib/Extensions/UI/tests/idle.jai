// An idle app has nothing to do but wait: for an event, a timer or the next look at the pointer.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    an_idle_ui_sleeps_until_its_timer_or_the_next_pointer_look :: () {
        ui := headless(.{ width = 100, height = 100 });

        defer free(*ui);

        expect(abs(idle_wait_seconds(*ui, 0) - POINTER_FAR_SECONDS) < 0.000001);

        mount(*ui, *ui, (u: *UI_State) {
            after(0.02, handler(u, (u: *UI_State) {}));
        });
        frame(*ui);

        expect(abs(idle_wait_seconds(*ui, ui.now) - 0.02) < 0.000001);
        expect(abs(idle_wait_seconds(*ui, ui.now + 10) - 0.001) < 0.000001, "a timer that is due does not wait");
    } @test

}
