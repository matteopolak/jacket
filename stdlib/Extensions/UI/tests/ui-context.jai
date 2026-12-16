// Nested push_ui, theme changes and releasing a UI's block.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    Nest :: struct {
        seen: bool;
    }

    push_ui_nests_on_the_current_ui :: () {
        first := headless();
        second := headless();

        defer {
            free(*first);
            free(*second);
        }

        expect(current_ui() == null);

        push_ui(*first);
        push_ui(*first);
        pop_ui();
        expect(current_ui() == *first);
        expect(context.reactive == *first.reactive);

        push_ui(*second);
        push_ui(*first);
        expect(current_ui() == *first);
        pop_ui();
        expect(current_ui() == *second);
        pop_ui();
        expect(current_ui() == *first);
        pop_ui();

        expect(current_ui() == null);
        expect(context.reactive == null);
    } @test

    the_theme_can_change_after_the_first_push :: () {
        ui := headless(.{ width = 200, height = 100, theme = .DARK });

        defer free(*ui);

        mount(*ui, *ui, (u: *UI_State) {
            for column(.{ grow = 1 }) label("themed");
        });
        frame(*ui);

        light := default_theme(.LIGHT);
        dark := default_theme(.DARK);

        // From outside, with the UI pushed once already.
        set_theme(*ui, light);
        frame(*ui);
        push_ui(*ui);
        expect(theme().background == light.background);
        pop_ui();
        expect(ui.theme_value.background == light.background);

        // From inside, with the UI pushed twice.
        push_ui(*ui);
        push_ui(*ui);
        set_theme(dark);
        pop_ui();
        expect(theme().background == dark.background);
        pop_ui();
        expect(ui.theme_value.background == dark.background);
    } @test

    releasing_a_ui_block_frees_the_block :: () {
        ui := New(UI_State);
        ui.* = headless(.{ width = 100, height = 100 });
        mount(ui, ui, (u: *UI_State) {
            label("x");
        });
        frame(ui);

        // The test runner's leak check fails the test if the block itself survives.
        release(ui);
    } @test
}
