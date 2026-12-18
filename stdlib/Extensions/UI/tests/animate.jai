// Hover, press and focus ease over the UI's own clock; nothing is redrawn once they settle.
#if OS != .WASM {
    #import "Basic";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    anim_start :: (ui: *UI_State, animate: bool = true) {
        ui.* = headless(.{ width = 300, height = 100, animate = animate });

        mount(ui, ui, (u: *UI_State) {
            for row(.{ gap = 10, padding = 10, align = .START }) {
                button("One");
                button("Two", .{ variant = .PRIMARY });
            }
        });
        frame(ui);
    }

    hover_on :: (ui: *UI_State, label: string) {
        node := find_label(ui, label);
        send_mouse_move(ui, node.rect.x + 4, node.rect.y + 4);
        frame(ui);
    }

    hover_eases_in_over_the_transition_time :: () {
        ui: UI_State;

        anim_start(*ui);
        defer free(*ui);

        one := find_label(*ui, "One");

        expect_equal(interaction_of(one).hover_t, 0.0);

        hover_on(*ui, "One");
        expect(interaction_of(one).hovered);
        expect_equal(interaction_of(one).hover_t, 0.0);
        expect(animating(*ui));

        ui.now += ui.transition_seconds / 2;
        frame(*ui);
        expect_near(interaction_of(one).hover_t, 0.5, 0.001);

        ui.now += ui.transition_seconds / 2;
        frame(*ui);
        expect_equal(interaction_of(one).hover_t, 1.0);
        expect(!animating(*ui));

        // The fill follows the eased value.
        expect(one.style.background != default_theme().surface_raised || one.style.gradient.a > 0);
    } @test

    leaving_eases_back_out :: () {
        ui: UI_State;

        anim_start(*ui);
        defer free(*ui);

        one := find_label(*ui, "One");

        hover_on(*ui, "One");
        ui.now += 1;
        frame(*ui);
        expect_equal(interaction_of(one).hover_t, 1.0);

        send_mouse_move(*ui, 250, 90);
        frame(*ui);
        ui.now += ui.transition_seconds / 4;
        frame(*ui);
        expect_near(interaction_of(one).hover_t, 0.75, 0.001);

        ui.now += 1;
        frame(*ui);
        expect_equal(interaction_of(one).hover_t, 0.0);
        expect(!animating(*ui));
    } @test

    a_settled_ui_does_no_work :: () {
        ui: UI_State;

        anim_start(*ui);
        defer free(*ui);

        hover_on(*ui, "One");
        ui.now += 1;
        frame(*ui);
        frame(*ui);

        reset_stats(*ui);
        ui.now += 5;
        expect(!needs_frame(*ui));
        frame(*ui);
        expect_equal(ui.stats.nodes_painted, 0);
        expect_equal(ui.stats.computations, 0);
    } @test

    each_step_repaints_only_the_node_that_eases :: () {
        ui: UI_State;

        anim_start(*ui);
        defer free(*ui);

        hover_on(*ui, "One");
        frame(*ui);
        reset_stats(*ui);

        ui.now += ui.transition_seconds / 4;
        frame(*ui);
        expect_equal(ui.stats.nodes_painted, 1);
    } @test

    without_animation_state_changes_are_instant :: () {
        ui: UI_State;

        anim_start(*ui, animate = false);
        defer free(*ui);

        hover_on(*ui, "One");
        expect_equal(interaction_of(find_label(*ui, "One")).hover_t, 1.0);
        expect(!animating(*ui));
    } @test

    press_eases_and_primary_buttons_darken :: () {
        ui: UI_State;

        anim_start(*ui);
        defer free(*ui);

        two := find_label(*ui, "Two");
        rest := two.style.background;

        hover_on(*ui, "Two");
        send_mouse_down(*ui);
        frame(*ui);
        ui.now += 1;
        frame(*ui);
        expect_equal(interaction_of(two).press_t, 1.0);
        expect(two.style.background.r < rest.r);
        expect_equal(two.style.shadow.color.a, 0.0);
    } @test

    the_focus_ring_shows_for_the_keyboard_only :: () {
        ui: UI_State;

        anim_start(*ui, animate = false);
        defer free(*ui);

        one := find_label(*ui, "One");

        // Focused by a click: no ring.
        click(*ui, one);
        frame(*ui);
        expect(interaction_of(one).focused);
        expect_equal(one.style.outline.a, 0.0);

        // The first key press shows it.
        send_key(*ui, .SHIFT);
        frame(*ui);
        expect(interaction_of(one).focus_visible);
        expect(one.style.outline.a > 0);
        expect_equal(one.style.outline_width, 2.0);

        // Pressing again with the pointer hides it.
        click(*ui, one);
        frame(*ui);
        expect_equal(one.style.outline.a, 0.0);
    } @test
}
