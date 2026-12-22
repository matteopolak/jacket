// The editor's viewport without a window: the camera's orbit, pan, zoom, glides and orthographic
// view, the gizmo's handles (hit in pixels, dragged with snapping, over several entities, undone in
// one step), marquee selection and the orientation widget.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import "Extensions/UI";
#import "Extensions/WebGPU";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

// An editor looking down -z at the origin from 10 units away, through a 400 by 300 viewport.
viewport_test_editor :: (game: *Game) -> *Editor {
    ed := create_editor(game, null, null, .{ demo_scene = false });
    ed.camera = .{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, fov = 60, distance = 10 };
    ed.viewport.width = 400;
    ed.viewport.height = 300;

    return ed;
}

viewport_pixel_of :: (ed: *Editor, p: Vec3) -> Vec2 {
    pixel, _ := world_to_pixel(ed.camera, ed.viewport.width, ed.viewport.height, p);
    return pixel;
}

viewport_near :: (a: Vec3, b: Vec3, tolerance: float) -> bool {
    return length(a - b) <= tolerance;
}

viewport_camera_orbits_pans_and_zooms :: (t: *Test) {
    camera := Fly_Camera.{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, distance = 10 };
    pivot := camera_pivot(camera);

    expect(viewport_near(pivot, .{ 0, 0, 0 }, 0.001));

    // Orbiting turns around the pivot and keeps the distance.
    orbit(*camera, 120, -40);
    expect(viewport_near(camera_pivot(camera), pivot, 0.001));
    expect(abs(length(camera.position - pivot) - 10) < 0.001);

    // Panning keeps the point under the pointer under the pointer.
    camera = .{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, distance = 10 };
    before, _ := world_to_pixel(camera, 400, 300, .{ 1, 1, 0 });

    pan(*camera, 30, -20, 300);
    after, _ := world_to_pixel(camera, 400, 300, .{ 1, 1, 0 });

    expect(abs(after.x - before.x - 30) < 0.05);
    expect(abs(after.y - before.y + 20) < 0.05);

    // Zooming in moves toward the pivot, not past it.
    camera = .{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, distance = 10 };
    for 1..5 dolly(*camera, 1);

    expect(camera.distance < 10 && camera.distance > 0);
    expect(viewport_near(camera_pivot(camera), .{ 0, 0, 0 }, 0.001));
} @test

viewport_camera_glides_and_snaps :: (t: *Test) {
    camera := Fly_Camera.{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, distance = 10 };

    snap_view(*camera, .TOP);
    expect(camera.glide > 0);
    ticks := 0;
    while camera_tick(*camera, 1.0 / 60) ticks += 1;

    expect(ticks > 5 && ticks < 30);
    expect(dot(camera_forward(camera), .{ 0, -1, 0 }) > 0.999);
    expect(viewport_near(camera_pivot(camera), .{ 0, 0, 0 }, 0.001));

    // Framing puts the centre in the middle of the view.
    focus_camera(*camera, .{ 4, 1, -2 }, 1, instant = true);
    pixel, visible := world_to_pixel(camera, 400, 300, .{ 4, 1, -2 });

    expect(visible);
    expect(abs(pixel.x - 199.5) < 0.5 && abs(pixel.y - 149.5) < 0.5);

    // Orthographic: pixels and rays agree.
    toggle_orthographic(*camera);
    expect(camera.orthographic);
    p := Vec3.{ 4.5, 1.2, -2 };

    pixel, visible = world_to_pixel(camera, 400, 300, p);
    expect(visible);
    ray := camera_pixel_ray(camera, 400, 300, pixel.x, pixel.y);

    expect(viewport_near(ray.direction, camera_forward(camera), 0.0001));
    closest := ray.origin + ray.direction * dot(p - ray.origin, ray.direction);

    expect(viewport_near(closest, p, 0.01));
} @test

viewport_gizmo_moves_along_axes_and_planes :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := viewport_test_editor(game);

    defer close_editor(ed);
    world := *game.world;

    box := create_entity(ed, .BOX, .{ 0, 0, 0 });

    select_only(ed, box);
    c := viewport_pixel_of(ed, .{});
    unit := world_per_pixel(ed.camera, 300, .{});

    // The handles, by where they are on screen.
    expect_equal(gizmo_hit_test(ed, c.x + 50, c.y), Gizmo_Handle.X);
    expect_equal(gizmo_hit_test(ed, c.x, c.y - 50), Gizmo_Handle.Y);
    expect_equal(gizmo_hit_test(ed, c.x, c.y), Gizmo_Handle.SCREEN);
    expect_equal(gizmo_hit_test(ed, c.x + 33, c.y - 33), Gizmo_Handle.XY);
    expect_equal(gizmo_hit_test(ed, c.x + 150, c.y + 100), Gizmo_Handle.NONE);
    expect_equal(gizmo_hit_test(ed, c.x + 33, c.y + 33), Gizmo_Handle.NONE); // the square sits in one quadrant

    // Along x, by 100 pixels: one undo step.
    undo_before := ed.undo.done.count;

    expect(gizmo_begin(ed, c.x + 50, c.y));
    gizmo_update(ed, c.x + 150, c.y);
    gizmo_end(ed);
    expect(viewport_near(get(world, box, Transform).position, .{ 100 * unit, 0, 0 }, 0.01));
    expect_equal(ed.undo.done.count, undo_before + 1);
    undo(ed);
    expect(viewport_near(get(world, box, Transform).position, .{}, 0.0001));

    // Snapped to half metres.
    ed.gizmo.snap = true;
    expect(gizmo_begin(ed, c.x + 50, c.y));
    gizmo_update(ed, c.x + 150, c.y);
    gizmo_end(ed);
    expect(viewport_near(get(world, box, Transform).position, .{ 4, 0, 0 }, 0.0001)); // 3.85 snaps to 4
    undo(ed);

    // Ctrl flips snapping for one drag.
    expect(gizmo_begin(ed, c.x + 50, c.y, flip_snap = true));
    gizmo_update(ed, c.x + 150, c.y);
    gizmo_end(ed);
    expect(abs(get(world, box, Transform).position.x - 100 * unit) < 0.01);
    undo(ed);
    ed.gizmo.snap = false;

    // In the xy plane: z stays.
    expect(gizmo_begin(ed, c.x + 33, c.y - 33));
    gizmo_update(ed, c.x + 73, c.y - 13);
    gizmo_end(ed);
    moved := get(world, box, Transform).position;

    expect(viewport_near(moved, .{ 40 * unit, -20 * unit, 0 }, 0.01));
    undo(ed);

    // Escape puts it back and records nothing.
    count := ed.undo.done.count;

    expect(gizmo_begin(ed, c.x + 50, c.y));
    gizmo_update(ed, c.x + 120, c.y);
    gizmo_cancel(ed);
    expect(viewport_near(get(world, box, Transform).position, .{}, 0.0001));
    expect_equal(ed.gizmo.active, Gizmo_Handle.NONE);
    _ = count;
} @test

viewport_gizmo_moves_a_selection_as_one :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := viewport_test_editor(game);

    defer close_editor(ed);
    world := *game.world;

    a := create_entity(ed, .BOX, .{ 0, 0, 0 });
    b := create_entity(ed, .BOX, .{ 2, 1, 0 });
    child := create_entity(ed, .BOX, .{ 0, 0, 0 });

    reparent(ed, child, b);
    select_only(ed, a);
    select_add(ed, b);
    select_add(ed, child); // moves with its parent, not twice
    select_add(ed, a); // primary: the gizmo sits on it
    child_before := world_position(world, child);

    c := viewport_pixel_of(ed, .{});
    unit := world_per_pixel(ed.camera, 300, .{});
    steps := ed.undo.done.count;

    expect(gizmo_begin(ed, c.x, c.y - 50));
    gizmo_update(ed, c.x, c.y - 150);
    gizmo_end(ed);
    lift := 100 * unit;

    expect(viewport_near(world_position(world, a), .{ 0, lift, 0 }, 0.01));
    expect(viewport_near(world_position(world, b), .{ 2, 1 + lift, 0 }, 0.01));
    expect(viewport_near(world_position(world, child), child_before + Vec3.{ 0, lift, 0 }, 0.01));

    undo(ed); // the whole drag, for every entity
    expect_equal(ed.undo.done.count, steps);
    expect(viewport_near(world_position(world, a), .{}, 0.001));
    expect(viewport_near(world_position(world, b), .{ 2, 1, 0 }, 0.001));
} @test

viewport_gizmo_rotates_and_scales :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := viewport_test_editor(game);

    defer close_editor(ed);
    world := *game.world;

    box := create_entity(ed, .BOX, .{ 0, 0, 0 });

    select_only(ed, box);

    // From above, the y ring is a circle of the gizmo's size around the box.
    ed.camera = .{ position = .{ 0, 10, 0 }, yaw = 0, pitch = -PITCH_LIMIT, distance = 10 };
    ed.gizmo.mode = .ROTATE;
    c := viewport_pixel_of(ed, .{});
    r := GIZMO_PIXELS;
    d := r * 0.70710677;

    expect_equal(gizmo_hit_test(ed, c.x + d, c.y - d), Gizmo_Handle.Y);
    expect_equal(gizmo_hit_test(ed, c.x + r * 1.18, c.y), Gizmo_Handle.VIEW_RING);
    expect_equal(gizmo_hit_test(ed, c.x + 20, c.y + 10), Gizmo_Handle.TRACKBALL);

    // A quarter turn, then 50 degrees snapped to 45.
    expect(gizmo_begin(ed, c.x + d, c.y - d));
    gizmo_update(ed, c.x - d, c.y - d);
    gizmo_end(ed);
    expect(abs(abs(quat_to_degrees(get(world, box, Transform).rotation).y) - 90) < 1);
    undo(ed);

    ed.gizmo.snap = true;
    s, k := dsincos(radians(95.0));

    expect(gizmo_begin(ed, c.x + d, c.y - d));
    gizmo_update(ed, c.x + r * k, c.y - r * s);
    gizmo_end(ed);
    expect(abs(abs(quat_to_degrees(get(world, box, Transform).rotation).y) - 45) < 0.01);
    expect(gizmo_readout(ed) == "");
    undo(ed);
    ed.gizmo.snap = false;

    // Scale: the centre scales evenly with the pointer's travel.
    ed.camera = .{ position = .{ 0, 0, 10 }, yaw = 0, pitch = 0, distance = 10 };
    ed.gizmo.mode = .SCALE;
    c = viewport_pixel_of(ed, .{});
    expect_equal(gizmo_hit_test(ed, c.x, c.y), Gizmo_Handle.UNIFORM);
    expect(gizmo_begin(ed, c.x, c.y));
    gizmo_update(ed, c.x + GIZMO_PIXELS, c.y);
    expect(gizmo_readout(ed).count > 0);
    gizmo_end(ed);
    expect(viewport_near(get(world, box, Transform).scale, .{ 2, 2, 2 }, 0.001));
    undo(ed);

    // And one axis on its own.
    expect(gizmo_begin(ed, c.x, c.y - 50));
    gizmo_update(ed, c.x, c.y - 100);
    gizmo_end(ed);
    scale := get(world, box, Transform).scale;

    expect(abs(scale.y - 2) < 0.01 && abs(scale.x - 1) < 0.0001);
} @test

viewport_marquee_and_orientation_widget :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := viewport_test_editor(game);

    defer close_editor(ed);

    left := create_entity(ed, .BOX, .{ -3, 0, 0 });
    right := create_entity(ed, .BOX, .{ 3, 0, 0 });

    clear_selection(ed);

    a := viewport_pixel_of(ed, .{ -4, 1, 0 });
    b := viewport_pixel_of(ed, .{ 0, -1, 0 });

    viewport_input(ed, .{ kind = .DOWN, button = .LEFT, x = a.x, y = a.y });
    viewport_input(ed, .{ kind = .MOVE, x = b.x, y = b.y });
    expect(ed.viewport.marquee);
    viewport_input(ed, .{ kind = .UP, button = .LEFT, x = b.x, y = b.y });
    expect_equal(ed.selection.count, 1);
    expect_equal(ed.primary, left);

    // Shift adds.
    c := viewport_pixel_of(ed, .{ 2, 1, 0 });
    e := viewport_pixel_of(ed, .{ 4, -1, 0 });

    viewport_input(ed, .{ kind = .DOWN, button = .LEFT, x = c.x, y = c.y });
    viewport_input(ed, .{ kind = .MOVE, x = e.x, y = e.y });
    viewport_input(ed, .{ kind = .UP, button = .LEFT, x = e.x, y = e.y, mods = .{ shift = true } });
    expect_equal(ed.selection.count, 2);
    expect(is_selected(ed, right));

    // Clicking the widget's top end looks straight down.
    clear_selection(ed);
    ends := view_widget_ends(ed);
    for ends if it.direction == .TOP {
        viewport_input(ed, .{ kind = .DOWN, button = .LEFT, x = it.position.x, y = it.position.y });
        viewport_input(ed, .{ kind = .UP, button = .LEFT, x = it.position.x, y = it.position.y });
    }

    for 1..60 viewport_update(ed, 1.0 / 60);

    expect(dot(camera_forward(ed.camera), .{ 0, -1, 0 }) > 0.999);
    expect_equal(ed.selection.count, 0); // the click did not select

    // Its label switches to orthographic.
    label := view_widget_label(ed);

    viewport_input(ed, .{ kind = .DOWN, button = .LEFT, x = label.x, y = label.y });
    expect(ed.camera.orthographic);
} @test

// Frames queued on a GPU slower than the editor's timer would make input wait for all of them, and each holds
// its staging memory until the GPU gets to it.
viewport_draws_no_more_frames_than_may_be_in_flight :: (t: *Test) {
    device: Gpu_Device;

    if !create_device(*device) {
        fail(t, "no WebGPU adapter");
        return;
    }

    defer close(*device);

    gpu := Gpu.{ instance = device.instance, adapter = device.adapter, device = device.device, queue = device.queue };
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := create_editor(game, null, *gpu, .{ demo_scene = false });

    defer close_editor(ed);
    viewport_resized(ed, 160, 120);

    // As many frames as may be are with the GPU: nothing more is drawn, whatever changed.
    ed.viewport_frames.in_flight = ed.viewport_frames.limit;
    render_viewport(ed);
    expect_equal(ed.renderer.stats.frames, 0);
    ed.viewport_frames.in_flight = 0;

    render_viewport(ed);
    expect_equal(ed.renderer.stats.frames, 1);
    expect_equal(ed.viewport_frames.in_flight, 1);

    // However fast they are asked for.
    for 1..20 {
        ed.camera.position.x += 0.1;
        render_viewport(ed);
        expect(ed.viewport_frames.in_flight <= ed.viewport_frames.limit, tprint("% frames in flight", ed.viewport_frames.in_flight));
    }

    wait_idle(*device);
    webgpu_frames_update(*ed.viewport_frames, gpu.instance);
    expect_equal(ed.viewport_frames.in_flight, 0);
} @test @needs(.GPU)
