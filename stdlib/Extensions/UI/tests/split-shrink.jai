// A split keeps its first pane inside the window.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Panes :: struct {
        position: *Signal(float);
    }

    panes_build :: (panes: *Panes) {
        panes.position = signal(300.0);

        for pane: split(.HORIZONTAL, panes.position, .{ min = 80 }) {
            if pane == 0 label("left");
            else label("right");
        }
    }

    a_split_clamps_its_first_pane_when_the_window_shrinks :: () {
        panes: Panes;
        ui := headless(.{ width = 500, height = 100 });

        defer free(*ui);

        mount(*ui, *panes, panes_build);
        frame(*ui);
        expect_near(find(*ui, .{ text = "left" }).parent.rect.w, 300.0, 0.01);

        resize(*ui, 200, 100);
        frame(*ui);

        first := find(*ui, .{ text = "left" }).parent;
        second := find(*ui, .{ text = "right" }).parent;

        expect_near(first.rect.w, 200.0 - default_theme().divider_size - 80, 0.01); // 200 less the divider and the smallest second pane
        expect_near(second.rect.w, 80.0, 0.01);
        expect_near(peek(panes.position), 300.0, 0.01); // what the user chose is kept

        resize(*ui, 500, 100);
        frame(*ui);
        expect_near(find(*ui, .{ text = "left" }).parent.rect.w, 300.0, 0.01);
    } @test
}
