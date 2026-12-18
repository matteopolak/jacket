// Scatter selected: copies each selected entity a few times around itself, with a random turn and size, and selects
// the copies. One undo step puts everything back.

SCATTER_COPIES :: 6;
SCATTER_RADIUS :: 3.0;

scatter_selected :: (ed: *Ed.Editor) {
    sources := Ed.selected_entities(ed);
    rng := Prng.{ state = cast(u64) (sources.count + 1) * 7919 };
    copies: [..] Entity;
    copies.allocator = temp;

    for source: sources {
        placed, ok := Ed.get_component(ed, source, Transform);
        if !ok continue;

        for 1..SCATTER_COPIES {
            copy := Ed.clone_entity(ed, source);
            if !is_valid(copy) continue;

            angle := next_float(*rng) * 2 * PI;
            distance := (0.4 + next_float(*rng) * 0.6) * SCATTER_RADIUS;
            size := 0.6 + next_float(*rng) * 0.8;

            moved := placed;
            moved.position = placed.position + Vec3.{ cos(angle) * distance, 0, sin(angle) * distance };
            moved.rotation = quat_axis_angle(.{ 0, 1, 0 }, next_float(*rng) * 2 * PI);
            moved.scale = placed.scale * size;

            Ed.set_component(ed, copy, moved);
            array_add(*copies, copy);
        }
    }

    Ed.select_entities(ed, copies);
    log("Scattered % copies", copies.count);
} @Command("Scatter selected") @Shortcut("Ctrl+Alt+S")
