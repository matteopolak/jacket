// Navigation in the editor: creating agents and obstacles, baking from the scene, and sending agents.

editor_navigation_creates_bakes_and_sends_agents :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := create_editor(game);

    defer close_editor(ed);
    world := *game.world;

    expect(navigation(game) != null); // the editor turns navigation on

    // An agent is a capsule with a Nav_Agent, made as one undo step.
    before := ed.undo.done.count;
    agent := create_navigation(ed, .AGENT, .{ 0, 0, 3 });

    expect(has(world, agent, Nav_Agent));
    expect(has(world, agent, Mesh_Renderer));
    expect_equal(get(world, agent, Nav_Agent).base_offset, 1.0);
    expect_equal(name_of(world, agent), "Nav Agent");
    icon, tint := entity_icon(game, agent);

    expect_equal(icon, Icon.NAV_AGENT);

    undo(ed);
    expect(!alive(world, agent));
    expect_equal(ed.undo.done.count, before);
    redo(ed);
    agent = find_entity(world, "Nav Agent"); // made again, under a new handle
    expect(alive(world, agent));
    expect_equal(get(world, agent, Nav_Agent).base_offset, 1.0);

    obstacle := create_navigation(ed, .OBSTACLE, .{ 3, 0, 0 });

    expect(has(world, obstacle, Nav_Obstacle));

    // The demo scene's floor bakes into a mesh.
    stats := editor_bake_navigation(ed);

    expect(stats.polygons > 0);
    expect(navigation(game).baked);
    expect(contains(navigation_summary(ed), "polygons"));

    // Shift and the right button send the selection; here straight through the model.
    select_only(ed, agent);
    point, found := nearest_nav_point(game, .{ 2, 0, 3 }, .{ 2, 2, 2 });

    expect(found);
    expect_equal(send_selection_to(ed, point), 1);
    expect(get(world, agent, Nav_Agent).has_destination);

    // The debug lines are drawn in the edit view when a flag is on.
    navigation(game).debug_flags = .POLYGONS;
    lines := game.debug.lines.count;

    draw_navigation_overlay(ed);
    expect(game.debug.lines.count > lines);
} @test
