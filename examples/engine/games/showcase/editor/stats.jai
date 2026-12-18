// The Stats pane: counts of what the scene holds and what is selected, kept up to date as it changes. The struct is the
// pane's state; the editor keeps it across reloads.

Stats_Pane :: struct @Pane("Stats") {
    draws: s32; // how many times the pane has been built
}

draw :: (pane: *Stats_Pane, ed: *Ed.Editor) {
    using UI;

    pane.draws += 1;

    label("Scene", .{ muted = true });

    label(ed, (ed: *Ed.Editor) -> string {
        Ed.watch_scene(ed);
        return tprint("% entities, % selected", entity_count(*ed.game.world), ed.selection.count);
    });

    label(ed, (ed: *Ed.Editor) -> string {
        Ed.watch_scene(ed);
        meshes, lights := 0, 0;

        for view: query(*ed.game.world, .[Transform], .[Editor_Only]) {
            for e: entities(view) {
                if has(*ed.game.world, e, Mesh_Renderer) meshes += 1;
                if has(*ed.game.world, e, Light) lights += 1;
            }
        }

        return tprint("% meshes, % lights", meshes, lights);
    });

    label(tprint("Built % times", pane.draws), .{ muted = true });
}
