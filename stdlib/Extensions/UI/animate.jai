// Animated state: hover, press and focus ease in and out instead of switching.
//
// Each node keeps `hover_t`, `press_t` and `focus_t` in its interaction signal: 0 to 1, moving
// toward the state's 0 or 1 over `UI_State.transition_seconds`. Widgets that fade read them with
// `interaction_of`, so a step of the animation redoes only their look. The clock is the UI's own
// (`ui.now`): a test advances it, nothing sleeps, and a frame with nothing animating does no work.

// Whether any animation is still running: the platform loop keeps drawing frames while it is.
//
// - ui: the UI to ask.
//
// ```jai
// ui := headless();
// defer free(*ui);
// assert(!animating(*ui));
// ```
animating :: (ui: *UI_State) -> bool {
    return ui.animating.count > 0;
}

#scope_module

// The values `hover_t`, `press_t` and `focus_t` are heading for.
ease_target :: (flag: bool) -> float {
    return ifx flag then 1.0 else 0.0;
}

// A node's state changed: queue it to ease, or, when it does not animate, set its values at once.
retarget :: (ui: *UI_State, node: *Node, interaction: *Interaction) {
    if !node.animated || ui.transition_seconds <= 0 {
        interaction.hover_t = ease_target(interaction.hovered);
        interaction.press_t = ease_target(interaction.pressed);
        interaction.focus_t = ease_target(interaction.focused);
        return;
    }

    if node.animating return;

    // A clock that was idle starts now, so the first step is not one huge jump.
    if !ui.animating.count ui.anim_time = ui.now;

    node.animating = true;
    array_add(*ui.animating, node);
}

// Moves `value` a step (above 0) toward the target of `flag`, stopping on it. Returns whether it
// moved, and whether it is now on the target.
ease_toward :: (value: *float, flag: bool, step: float) -> moved: bool, reached: bool {
    target := ease_target(flag);

    if value.* < target {
        value.* += step;
        if value.* < target return true, false;
    } else if value.* > target {
        value.* -= step;
        if value.* > target return true, false;
    } else {
        return false, true;
    }

    value.* = target;

    return true, true;
}

// Move every queued node a step toward its targets, by the time since the last step.
update_animations :: (ui: *UI_State) {
    if !ui.animating.count return;

    step := cast(float) ((ui.now - ui.anim_time) / ui.transition_seconds);

    ui.anim_time = ui.now;

    if step <= 0 return;

    i := ui.animating.count - 1;

    while i >= 0 {
        node := ui.animating[i];
        interaction := peek(*node.interaction);

        hover_moved, hover_done := ease_toward(*interaction.hover_t, interaction.hovered, step);
        press_moved, press_done := ease_toward(*interaction.press_t, interaction.pressed, step);
        focus_moved, focus_done := ease_toward(*interaction.focus_t, interaction.focused, step);

        if hover_moved || press_moved || focus_moved set(*node.interaction, interaction);

        if hover_done && press_done && focus_done {
            node.animating = false;
            array_ordered_remove_by_index(*ui.animating, i);
        }

        i -= 1;
    }
}

// The last input was a key (or a pointer): the focused node's ring shows (or hides).
set_keyboard_mode :: (ui: *UI_State, keyboard: bool) {
    if ui.keyboard_mode == keyboard return;

    ui.keyboard_mode = keyboard;

    if !ui.focus return;

    interaction := peek(*ui.focus.interaction);
    interaction.focus_visible = keyboard && interaction.focused;
    set(*ui.focus.interaction, interaction);
}
