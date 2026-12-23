// Renders small procedural scenes offscreen (lavapipe in CI, any GPU elsewhere) and checks the
// pixels, the absence of WebGPU validation errors, and the renderer's own counters: GPU culling,
// occlusion, batching and the frame graph's texture reuse.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Color";
#import "Extensions/Testing";
#import "Extensions/WebGPU";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
Scene_Engine :: #import,dir "../modules/Engine";

Render_Fixture :: struct {
    gpu: Gpu_Device;
    game: *Game;
    renderer: *Scene_Engine.Renderer; // the engine's, not the UI's that the editor tests import
    target: Gpu_Texture;
}

NO_ADAPTER :: "no WebGPU adapter: `--needs gpu` is for runs that have one (Mesa lavapipe on Linux, WARP on Windows, Metal on a Mac)";

RENDER_W :: 160;
RENDER_H :: 96;

// Small settings so lavapipe stays quick.
test_settings :: () -> Render_Settings {
    s: Render_Settings;
    s.shadow_size = 512;
    s.gi_spacing = 4;
    s.gi_rays = 32;
    s.gi_max_probes = 256;
    s.gi_probes_per_frame = 256;

    return s;
}

// Opens a device, a game and a renderer with a target to draw into. Without an adapter the test fails: the
// tests that call this are `@needs(.GPU)`, so the run said it has one.
open_fixture :: (t: *Test, f: *Render_Fixture, settings := test_settings()) -> bool {
    if !create_device(*f.gpu) {
        fail(t, NO_ADAPTER);
        return false;
    }

    begin_error_scope(*f.gpu);
    f.game = create_game(.{ window = false, threads = 0 });
    f.renderer = create_renderer(*f.gpu, .RGBA8Unorm, settings);
    f.target = create_texture(*f.gpu, RENDER_W, RENDER_H, .RGBA8Unorm, .RenderAttachment | .CopySrc | .TextureBinding);

    return true;
}

// Fails the test on a WebGPU validation error, then frees the fixture.
close_fixture :: (t: *Test, f: *Render_Fixture) {
    wait_idle(*f.gpu);
    message := check_errors(*f.gpu);
    if message.count fail(t, tprint("WebGPU validation error: %", message));

    release(*f.target);
    destroy_renderer(f.renderer);
    destroy_game(f.game);
    close(*f.gpu);
}

// A plain material of a colour.
material :: (game: *Game, color: Color, roughness := 0.6, metallic := 0.0) -> Material_Handle {
    return add_material(*game.assets, .{ base_color = color, roughness = roughness, metallic = metallic });
}

// A floor, a red box and a white sphere, lit by a sun, seen from above and in front.
build_basic_scene :: (game: *Game) {
    plane := add_mesh(*game.assets, make_plane(20));
    box := add_mesh(*game.assets, make_box());
    sphere := add_mesh(*game.assets, make_sphere(0.5, 16, 8));

    w := *game.world;

    spawn_with(w, Transform.{}, Mesh_Renderer.{ mesh = plane, material = material(game, .{ 0.2, 0.6, 0.2, 1 }) });
    spawn_with(w, Transform.{ position = .{ 0, 0.5, 0 } }, Mesh_Renderer.{ mesh = box, material = material(game, .{ 0.9, 0.1, 0.1, 1 }) });
    spawn_with(w, Transform.{ position = .{ 2, 0.5, 0 } }, Mesh_Renderer.{ mesh = sphere, material = material(game, .{ 1, 1, 1, 1 }, 0.3) });
    spawn_sun(game, .{ -0.4, -1, -0.3 });
    spawn_camera(game, .{ 0, 3, 6 }, .{ 0, 0.5, 0 });
}

frame :: (f: *Render_Fixture) {
    tick(f.game, 1.0 / 60);
    render(f.renderer, f.game, f.target);
}

pixel :: (pixels: [] u8, x: s64, y: s64) -> Vec3 {
    i := (y * RENDER_W + x) * 4;
    return .{ pixels[i] / 255.0, pixels[i + 1] / 255.0, pixels[i + 2] / 255.0 };
}

render_draws_the_scene :: (t: *Test) {
    f: Render_Fixture;
    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);

    build_basic_scene(f.game);
    frame(*f);
    frame(*f);

    pixels := read_pixels(f.renderer, f.target);

    defer array_free(pixels);
    assert(pixels.count == RENDER_W * RENDER_H * 4);

    // The box fills the middle of the image and is red.
    center := pixel(pixels, RENDER_W / 2, RENDER_H / 2);

    assert(center.x > center.y + 0.15 && center.x > center.z + 0.15, "box should be red, got %", center);

    // The top rows are sky: blue above red.
    sky := pixel(pixels, 4, 2);

    assert(sky.z > sky.x, "sky should be blue, got %", sky);

    // The bottom rows are the green floor.
    floor := pixel(pixels, 8, RENDER_H - 3);

    assert(floor.y > floor.x && floor.y > floor.z, "floor should be green, got %", floor);

    sync_stats(f.renderer);
    stats := f.renderer.stats;

    assert(stats.instances == 3);
    assert(stats.visible == 3, "all three instances are on screen, got %", stats.visible);
    assert(stats.gpu_stats_frames >= 1);
} @test @needs(.GPU)

render_with_every_effect_off_is_valid :: (t: *Test) {
    settings := test_settings();
    settings.shadows = false;
    settings.ssao = false;
    settings.ssr = false;
    settings.gi = false;
    settings.fxaa = false;

    f: Render_Fixture;
    if !open_fixture(t, *f, settings) return;

    defer close_fixture(t, *f);

    build_basic_scene(f.game);
    frame(*f);

    pixels := read_pixels(f.renderer, f.target);

    defer array_free(pixels);
    center := pixel(pixels, RENDER_W / 2, RENDER_H / 2);

    assert(center.x > center.y && center.x > center.z, "box should be red, got %", center);

    // Turning effects back on at run time rebuilds the graph and still renders.
    f.renderer.settings = test_settings();
    frame(*f);
    assert(f.renderer.graph.stats.compiles == 2);
} @test @needs(.GPU)

// The shadow maps are drawn again only when something that casts one, or the light's view, changed.
render_keeps_shadow_maps_until_a_caster_changes :: (t: *Test) {
    f: Render_Fixture;
    settings := test_settings();
    settings.gi = false; // still converging from frame to frame, which would tell the two apart

    if !open_fixture(t, *f, settings) return;

    defer close_fixture(t, *f);

    build_basic_scene(f.game);

    box := spawn_with(*f.game.world, Transform.{ position = .{ -2, 0.5, 0 } }, Mesh_Renderer.{ mesh = add_mesh(*f.game.assets, make_box()), material = material(f.game, .{ 1, 1, 0, 1 }) });

    frame(*f);
    frame(*f);

    // A frame that differs in what no shadow depends on.
    f.renderer.settings.exposure = 1.5;
    frame(*f);
    assert(f.renderer.stats.shadow_draws == 0, "unchanged casters were drawn again: %", f.renderer.stats.shadow_draws);
    kept := read_pixels(f.renderer, f.target);

    defer array_free(kept);

    f.renderer.settings.reuse_frames = false; // draws everything
    frame(*f);
    assert(f.renderer.stats.shadow_draws > 0);
    drawn := read_pixels(f.renderer, f.target);

    defer array_free(drawn);

    for kept assert(abs(cast(int) it - cast(int) drawn[it_index]) <= 2, "kept shadows differ from drawn ones at byte %", it_index);

    f.renderer.settings.reuse_frames = true;
    frame(*f);
    get(*f.game.world, box, Transform).position.x = -3;
    frame(*f);
    assert(f.renderer.stats.shadow_draws > 0, "a moved caster left its old shadow");
} @test @needs(.GPU)

render_batches_instances_of_one_mesh :: (t: *Test) {
    f: Render_Fixture;
    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);

    box := add_mesh(*f.game.assets, make_box(.{ 0.3, 0.3, 0.3 }));
    m := material(f.game, .{ 0.8, 0.5, 0.2, 1 });

    for x: 0..9 for z : 0..9 {
        spawn_with(*f.game.world, Transform.{ position = .{ x - 4.5, 0.2, -z * 1.0 } }, Mesh_Renderer.{ mesh = box, material = m });
    }

    spawn_sun(f.game, .{ 0, -1, -0.2 });
    spawn_camera(f.game, .{ 0, 6, 6 }, .{ 0, 0, -4 });

    frame(*f);
    sync_stats(f.renderer);
    stats := f.renderer.stats;

    // A hundred boxes are one batch: one draw per view, however many instances.
    assert(stats.instances == 100);
    assert(stats.batches == 1);
    camera_draws := stats.draws - stats.shadow_draws;

    // Depth prepass and lit pass draw the batch once each; the sky is one more.
    assert(camera_draws == 3, "camera draws: %", camera_draws);
    assert(stats.shadow_draws == CASCADES);
    assert(stats.visible == 100, "visible: %", stats.visible);
} @test @needs(.GPU)

render_culls_behind_the_camera_and_behind_walls :: (t: *Test) {
    f: Render_Fixture;
    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);

    box := add_mesh(*f.game.assets, make_box());
    wall := add_mesh(*f.game.assets, make_box(.{ 30, 20, 0.5 }));
    m := material(f.game, .{ 0.7, 0.7, 0.7, 1 });
    w := *f.game.world;

    // The wall fills the view; twenty boxes hide behind it and five are behind the camera.
    spawn_with(w, Transform.{ position = .{ 0, 0, -3 } }, Mesh_Renderer.{ mesh = wall, material = m });

    for 0..19 {
        row := it / 5; // five to a row
        spawn_with(w, Transform.{ position = .{ (it % 5) * 1.5 - 3, row * 1.5 - 2, -10 } }, Mesh_Renderer.{ mesh = box, material = m });
    }

    for 0..4 spawn_with(w, Transform.{ position = .{ it * 2.0 - 4, 0, 12 } }, Mesh_Renderer.{ mesh = box, material = m });

    spawn_camera(f.game, .{ 0, 0, 5 }, .{ 0, 0, 0 });

    // The first frame has no depth pyramid yet; the second and later test against it.
    for 1..3 {
        frame(*f);
        sync_stats(f.renderer);
    }

    stats := f.renderer.stats;

    assert(stats.frustum_culled == 5, "frustum culled: %", stats.frustum_culled);
    assert(stats.occlusion_culled == 20, "occlusion culled: %", stats.occlusion_culled);
    assert(stats.visible == 1, "only the wall is visible, got %", stats.visible);

    // With occlusion culling off, the hidden boxes are drawn.
    f.renderer.settings.occlusion_culling = false;
    frame(*f);
    sync_stats(f.renderer);
    assert(f.renderer.stats.occlusion_culled == 0);
    assert(f.renderer.stats.visible == 21);
} @test @needs(.GPU)

render_global_illumination_bounces_light_into_shadow :: (t: *Test) {
    settings := test_settings();
    // No sky light, so shadowed surfaces get only what bounces.
    settings.sky_top = .{};
    settings.sky_horizon = .{};
    settings.ground = .{};
    settings.ssao = false;
    settings.ssr = false;

    measure :: (t: *Test, settings: Render_Settings) -> float, bool {
        f: Render_Fixture;
        if !open_fixture(t, *f, settings) return 0, false;

        defer close_fixture(t, *f);

        // A bright floor in the sun and a roof that shades a box under it.
        plane := add_mesh(*f.game.assets, make_plane(20));
        roof := add_mesh(*f.game.assets, make_box(.{ 3, 0.2, 3 }));
        box := add_mesh(*f.game.assets, make_box());
        white := material(f.game, .{ 0.9, 0.9, 0.9, 1 });
        w := *f.game.world;

        spawn_with(w, Transform.{}, Mesh_Renderer.{ mesh = plane, material = white });
        spawn_with(w, Transform.{ position = .{ 0, 2.5, 0 } }, Mesh_Renderer.{ mesh = roof, material = white });
        spawn_with(w, Transform.{ position = .{ 0, 0.5, 0 } }, Mesh_Renderer.{ mesh = box, material = white });
        spawn_sun(f.game, .{ 0.05, -1, 0.05 }, 4);
        spawn_camera(f.game, .{ 0, 1.2, 4 }, .{ 0, 0.6, 0 });

        for 1..4 frame(*f);

        pixels := read_pixels(f.renderer, f.target);

        defer array_free(pixels);

        if settings.gi assert(f.renderer.gi.ready && f.renderer.gi.stats.rays > 0);

        p := pixel(pixels, RENDER_W / 2, RENDER_H / 2);

        return p.x + p.y + p.z, true;
    }

    settings.gi = false;
    without, ok := measure(t, settings);
    if !ok skip(t, "no WebGPU adapter");

    settings.gi = true;
    with, with_ok := measure(t, settings);

    assert(with_ok, "the GPU opened once but not twice");

    assert(without < 0.05, "a shadowed box with no sky is dark without GI, got %", without);
    assert(with > without + 0.05, "GI should light the shadowed box: % vs %", with, without);
} @test @needs(.GPU)

render_sprites_text_and_lines :: (t: *Test) {
    f: Render_Fixture;
    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);

    w := *f.game.world;
    texture := add_texture(*f.game.assets, make_solid(.[255, 0, 255, 255]));

    spawn_with(w, Transform.{ position = .{ 20, 20, 0 } }, Sprite.{ texture = texture, size = .{ 24, 24 }, screen_space = true });
    white := add_texture(*f.game.assets, make_solid(.[255, 255, 255, 255]));
    grey := to_linear(Srgba8.{ 128, 128, 128, 255 });

    spawn_with(w, Transform.{ position = .{ 60, 20, 0 } }, Sprite.{ texture = white, size = .{ 24, 24 }, color = grey, screen_space = true });
    spawn_with(w, Transform.{ position = .{ 100, 60, 0 } }, Text.{ text = intern("HI"), size = 16, color = .{ 1, 1, 0, 1 } });
    spawn_camera(f.game, .{ 0, 0, 5 }, .{ 0, 0, 0 });

    tick(f.game, 1.0 / 60);
    line(*f.game.debug, .{ -10, 0, 0 }, .{ 10, 0, 0 }, .{ 0, 1, 1, 1 });
    render(f.renderer, f.game, f.target);

    pixels := read_pixels(f.renderer, f.target);

    defer array_free(pixels);

    magenta := pixel(pixels, 20, 20);

    assert(magenta.x > 0.9 && magenta.y < 0.1 && magenta.z > 0.9, "sprite: %", magenta);

    // The target is not sRGB, so a screen-space colour arrives encoded: sRGB 128 stays 128.
    middle := pixel(pixels, 60, 20);

    assert(abs(middle.x - 128.0 / 255) < 0.01, "encoded grey: %", middle);

    // Some pixel of the text is yellow.
    yellow := false;

    for y: 60..76 for x : 100..124 {
        p := pixel(pixels, x, y);
        if p.x > 0.8 && p.y > 0.8 && p.z < 0.3 yellow = true;
    }

    assert(yellow, "the label's glyphs are drawn");

    // The line crosses the middle row.
    cyan := false;

    for y: RENDER_H / 2 - 2..RENDER_H / 2 + 2 {
        p := pixel(pixels, RENDER_W / 2, y);
        if p.y > 0.5 && p.z > 0.5 && p.x < 0.4 cyan = true;
    }

    assert(cyan, "the debug line is drawn");
    assert(f.renderer.stats.sprites == 4 && f.renderer.stats.lines == 1);
} @test @needs(.GPU)

frame_graph_culls_and_reuses_textures :: (t: *Test) {
    gpu: Gpu_Device;
    if !create_device(*gpu) {
        fail(t, NO_ADAPTER);
        return;
    }

    defer close(*gpu);

    nop :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {}

    graph: Frame_Graph;

    defer free(*graph);
    desc := Graph_Texture_Desc.{ width = 8, height = 8, format = .RGBA8Unorm };
    a := declare(*graph, "a", desc);
    b := declare(*graph, "b", desc);
    c := declare(*graph, "c", desc);
    unused := declare(*graph, "unused", desc);

    p := add_pass(*graph, "make a", nop, null);

    writes(*graph, p, a);
    p = add_pass(*graph, "a to b", nop, null);
    reads(*graph, p, a);
    writes(*graph, p, b);
    p = add_pass(*graph, "nobody reads this", nop, null);
    writes(*graph, p, unused);
    p = add_pass(*graph, "b to c", nop, null);
    reads(*graph, p, b);
    writes(*graph, p, c);
    output(*graph, c);
    compile(*graph, *gpu);

    // The pass whose output nobody reads is dropped, and `c` reuses `a`'s texture once `a` is
    // dead: three textures declared, two made.
    assert(graph.stats.culled_passes == 1);
    assert(graph.stats.passes == 3);
    assert(graph.stats.transient_textures == 3);
    assert(graph.stats.physical_textures == 2);
    assert(texture_of(*graph, a).texture == texture_of(*graph, c).texture);
    assert(texture_of(*graph, a).texture != texture_of(*graph, b).texture);
} @test @needs(.GPU)

// A bar skinned to the demo arm, bottom corners to the shoulder and top corners to the elbow, leans
// left on the GPU when the elbow bends: its top swings from (0, 2) to about (-0.93, 1.36).
render_skins_meshes_on_the_gpu :: (t: *Test) {
    draw_skinned_bar(t, 0);
} @test @needs(.GPU)

// Every one of a vertex's four joint slots reaches the shader: the elbow joint sits in slot 1, then
// slot 3, with all the weight there.
render_skins_through_every_joint_slot :: (t: *Test) {
    draw_skinned_bar(t, 1);
    draw_skinned_bar(t, 3);
} @test @needs(.GPU)

// Draws a bar skinned to the demo arm, its upper half bound to the elbow through joint slot `slot`,
// and checks that it bends.
draw_skinned_bar :: (t: *Test, slot: s64) {
    settings := test_settings();
    settings.gi = false;

    f: Render_Fixture;
    if !open_fixture(t, *f, settings) return;

    defer close_fixture(t, *f);

    game := f.game;
    lib := enable_animation(game);
    skeleton := add_skeleton(lib, make_demo_arm());
    graph := add_graph(lib, make_single_clip_graph(add_clip(lib, make_demo_arm_clip())));

    bar := make_box(.{ 0.3, 2, 0.3 });

    array_resize(*bar.skin, bar.vertices.count);

    for *bar.vertices {
        it.position.y += 1;
        skin: Skin_Vertex;
        skin.joints[slot] = cast(u16) ifx it.position.y < 1 then 0 else 1;
        skin.weights.e[slot] = 1;
        bar.skin[it_index] = skin;
    }

    compute_bounds(*bar);
    mesh := add_mesh(*game.assets, bar);

    spawn_with(*game.world, Transform.{}, Mesh_Renderer.{ mesh = mesh, material = material(game, .{ 0.9, 0.1, 0.1, 1 }) },
        Animator.{ skeleton = skeleton, graph = graph });
    spawn_sun(game, .{ 0, -0.3, -1 });
    spawn_camera(game, .{ 0, 1, 6 }, .{ 0, 1, 0 });

    // Half a second in, the elbow is bent the most (1.2 radians about z).
    for 1..29 tick(game, 1.0 / 60);

    frame(*f);

    pixels := read_pixels(f.renderer, f.target);

    defer array_free(pixels);

    red :: (p: Vec3) -> bool {
        return p.x > p.y + 0.2 && p.x > p.z + 0.2;
    }

    // About 14 pixels per unit with (0, 1) at the centre: (-0.47, 0.68) is halfway along the leaning
    // bar; (0, 1) and (0, 1.8) are on the straight bar of the bind pose.
    assert(red(pixel(pixels, 73, 52)), "through slot %, the bar should lean left, got %", slot, pixel(pixels, 73, 52));
    assert(!red(pixel(pixels, 80, 48)), "the bind pose should be gone, got %", pixel(pixels, 80, 48));
    assert(!red(pixel(pixels, 80, 37)), "nothing should be straight above, got %", pixel(pixels, 80, 37));
    assert(f.renderer.scene.stats.skinned_instances == 1);
    assert(f.renderer.scene.stats.palette_joints == 3);
}

// Screen-space sprites count from the view's `ui_origin`.
render_screen_sprites_start_at_the_ui_origin :: (t: *Test) {
    f: Render_Fixture;

    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);

    texture := add_texture(*f.game.assets, make_solid(.[255, 0, 255, 255]));

    spawn_with(*f.game.world, Transform.{ position = .{ 20, 20, 0 } }, Sprite.{ texture = texture, size = .{ 24, 24 }, screen_space = true });
    spawn_camera(f.game, .{ 0, 0, 5 }, .{ 0, 0, 0 });
    tick(f.game, 1.0 / 60);

    view := camera_view(f.game, main_camera(f.game));

    magenta :: (p: Vec3) -> bool {
        return p.x > 0.9 && p.y < 0.1 && p.z > 0.9;
    }

    render_view(f.renderer, f.game, f.target, view);
    pixels := read_pixels(f.renderer, f.target);

    expect(magenta(pixel(pixels, 30, 30)));
    array_free(pixels);

    view.ui_origin = .{ 0, 40 };
    render_view(f.renderer, f.game, f.target, view);
    pixels = read_pixels(f.renderer, f.target);
    defer array_free(pixels);

    expect(!magenta(pixel(pixels, 30, 30)));
    expect(magenta(pixel(pixels, 30, 70)));
} @test @needs(.GPU)

// Screen-space text starts at the view's `ui_origin`, wraps between words inside its `ui_width`
// (a word wider than the line breaks between letters), keeps the gap on its left on its right as
// well, and with no width wraps at the target's edge. Glyph quads reach past their letters by the
// distance field's spread, and a glyph can also start left of its pen, as the hook of a "j" does, so the
// edges are checked to within the farthest any glyph of the text reaches.
render_screen_text_wraps_inside_the_ui_width :: (t: *Test) {
    f: Render_Fixture;

    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);

    SIZE :: 8.0;
    TEXT :: "aa bbb cc dddd abcdefghijklmnop";
    label := spawn_text(f.game, TEXT, .{ 0, 0, 0 }, size = SIZE);

    spawn_camera(f.game, .{ 0, 0, 5 }, .{ 0, 0, 0 });
    tick(f.game, 1.0 / 60);

    pad := cast(float) Font_Module.SDF_SPREAD_PIXELS / Font_Module.SDF_PIXELS * SIZE + 0.01;

    // Lays the text out and returns the leftmost and rightmost glyph edges and the number of rows.
    glyphs :: (f: *Render_Fixture, view: Render_View) -> left: float, right: float, rows: int {
        render_view(f.renderer, f.game, f.target, view);

        left := cast(float) RENDER_W;
        right := 0.0;
        rows: [..] int;
        rows.allocator = temp;

        for f.renderer.sprites {
            if it.params[1] & SPRITE_SDF == 0 continue;

            left = min(left, it.origin.x);
            right = max(right, it.origin.x + it.axis_x.x);
            // Lines are 1.25 sizes apart; a glyph's bottom is within a few pixels of its baseline.
            array_add_if_unique(*rows, cast(int) floor(it.origin.y / (1.25 * SIZE) + 0.5));
        }

        return left, right, rows.count;
    }

    view := camera_view(f.game, main_camera(f.game));
    view.ui_origin = .{ 10, 0 };

    left, right, rows := glyphs(*f, view);

    // How far left of its pen any glyph of the text starts, its spread included, in pixels (0 or less).
    face := font_for(*f.game.fonts, "", 400, false);
    reach := 0.0;

    for letter: TEXT reach = min(reach, Font_Module.get_sdf_glyph(*f.game.fonts.text, letter, face).left * SIZE);

    margin := max(pad, 0.01 - reach);

    expect(left >= 10 - margin && left <= 10 + pad, tprint("the first glyph starts at %", left));
    expect(right <= RENDER_W + pad, tprint("with no width a glyph ends at %", right));
    expect(rows >= 1);

    view.ui_width = 40;
    left, right, rows = glyphs(*f, view);
    expect(left >= 10 - margin, tprint("a glyph starts at %, left of the origin", left));
    expect(right <= 50 + pad, tprint("a glyph ends at %, past the width", right));
    expect(rows >= 4, tprint("% rows", rows)); // about 150 pixels of text in lines of 40

    // A label 5 pixels in keeps 5 pixels clear on the right as well.
    get(*f.game.world, label, Transform).position.x = 5;
    tick(f.game, 1.0 / 60);
    left, right, rows = glyphs(*f, view);
    expect(left >= 15 - margin, tprint("a glyph starts at %, left of the margin", left));
    expect(right <= 45 + pad, tprint("a glyph ends at %, inside the margin", right));
} @test @needs(.GPU)

// Right-to-left screen-space text grows left from its anchor, so with no box it wraps before the view's
// left edge, keeping as much clear there as there is right of the anchor.
render_right_to_left_screen_text_wraps_toward_the_left_edge :: (t: *Test) {
    f: Render_Fixture;

    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);

    SIZE :: 8.0;
    hebrew := "\xd7\x90\xd7\x91 \xd7\x92\xd7\x93 \xd7\x94\xd7\x95 \xd7\x96\xd7\x97 \xd7\x98\xd7\x99";

    // 35 pixels into a view 40 wide from x 10: the anchor is at 45, 5 from the right edge.
    spawn_text(f.game, hebrew, .{ 35, 0, 0 }, size = SIZE);
    spawn_camera(f.game, .{ 0, 0, 5 }, .{ 0, 0, 0 });
    tick(f.game, 1.0 / 60);

    view := camera_view(f.game, main_camera(f.game));
    view.ui_origin = .{ 10, 0 };
    view.ui_width = 40;
    render_view(f.renderer, f.game, f.target, view);

    pad := cast(float) Font_Module.SDF_SPREAD_PIXELS / Font_Module.SDF_PIXELS * SIZE + 0.01;
    left := cast(float) RENDER_W;
    right := 0.0;
    rows: [..] int;
    rows.allocator = temp;

    for f.renderer.sprites {
        if it.params[1] & SPRITE_SDF == 0 continue;

        left = min(left, it.origin.x);
        right = max(right, it.origin.x + it.axis_x.x);
        array_add_if_unique(*rows, cast(int) floor(it.origin.y / (1.25 * SIZE) + 0.5));
    }

    expect(right <= 45 + pad, tprint("a glyph ends at %, right of the anchor", right));
    expect(left >= 15 - pad, tprint("a glyph starts at %, inside the margin", left));
    expect(rows.count >= 2, tprint("% rows", rows.count));
} @test @needs(.GPU) @needs(.TEST_FONT)

// Text in the world is a surface in the scene, drawn with the camera's depth; the SDF atlas is copied
// to the GPU once and again only when a frame adds glyphs.
render_world_text_is_drawn_in_the_scene_and_the_atlas_uploads_once :: (t: *Test) {
    f: Render_Fixture;

    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);

    spawn_with(*f.game.world, Transform.{}, Text.{ text = intern("HI"), size = 2, color = .{ 1, 1, 0, 1 }, screen_space = false, in_world = true, align = .CENTER, vertical = .MIDDLE });
    spawn_camera(f.game, .{ 0, 0, 5 }, .{ 0, 0, 0 });
    tick(f.game, 1.0 / 60);

    view := camera_view(f.game, main_camera(f.game));

    render_view(f.renderer, f.game, f.target, view);
    render_view(f.renderer, f.game, f.target, view);

    expect_equal(f.renderer.stats.sdf_uploads, 1);
    expect_equal(f.renderer.world_sprite_count, 2);

    pixels := read_pixels(f.renderer, f.target);

    defer array_free(pixels);

    yellow := 0;

    for y: 0..RENDER_H - 1 for x : 0..RENDER_W - 1 {
        p := pixel(pixels, x, y);
        if p.x > 0.5 && p.y > 0.5 && p.z < 0.3 yellow += 1;
    }

    expect(yellow > 20, tprint("% yellow pixels", yellow));
} @test @needs(.GPU) @needs(.TEST_FONT)

render_times_each_pass_on_the_gpu :: (t: *Test) {
    f: Render_Fixture;
    if !open_fixture(t, *f) return;

    defer close_fixture(t, *f);
    if !f.gpu.has_timestamps skip(t, "the adapter has no timestamp queries");

    build_basic_scene(f.game);
    frame(*f); // drawn after the tick, so its times belong to the next frame
    tick(f.game, 1.0 / 60);
    sync_stats(f.renderer);

    // One GPU zone per pass that ran, in the graph's order, filed into the frame that drew them.
    record := last_frame(*f.game.profiler);
    gpu_zones: [..] string;
    gpu_zones.allocator = temp;
    for record.zones if it.gpu array_add(*gpu_zones, it.name);

    order := f.renderer.graph.order;

    assert(gpu_zones.count == order.count, "% GPU zones for % passes", gpu_zones.count, order.count);
    for order assert(gpu_zones[it_index] == f.renderer.graph.passes[it].name);

    assert(f.renderer.timer.zones_reported == order.count);
    assert(record.gpu_duration >= 0);
} @test @needs(.GPU)

render_reuses_a_frame_that_would_not_change :: (t: *Test) {
    settings := test_settings();
    settings.gi = false;

    f: Render_Fixture;
    if !open_fixture(t, *f, settings) return;

    defer close_fixture(t, *f);

    build_basic_scene(f.game);

    // The first frames fill the target; then nothing moves, so nothing is drawn again.
    for 1..3 frame(*f);

    drawn := f.renderer.stats.frames;

    for 1..5 frame(*f);

    expect_equal(f.renderer.stats.frames, drawn);
    expect_equal(f.renderer.stats.frames_reused, 8 - drawn);
    // A reused frame still writes its uniforms. Left unsubmitted, the staging memory behind them
    // grows with every frame until the device runs out and is lost.
    expect_equal(f.renderer.gpu.unsubmitted_bytes, 0);

    // Moving the box draws again, as does a change of settings.
    box := get(*f.game.world, Entity.{ 1, 1 }, Transform);

    expect(box != null && box.position.y == 0.5);
    box.position.x += 0.5;
    frame(*f);
    expect_equal(f.renderer.stats.frames, drawn + 1);

    f.renderer.settings.exposure *= 2;
    frame(*f);
    expect_equal(f.renderer.stats.frames, drawn + 2);

    // Into another texture, the frame is drawn whatever happened before.
    other := create_texture(*f.gpu, RENDER_W, RENDER_H, .RGBA8Unorm, .RenderAttachment | .CopySrc | .TextureBinding);

    defer release(*other);
    tick(f.game, 1.0 / 60);
    render(f.renderer, f.game, other);
    expect_equal(f.renderer.stats.frames, drawn + 3);
} @test @needs(.GPU)

render_leaves_refinement_for_later_when_told_to :: (t: *Test) {
    settings := test_settings();
    settings.gi_max_probes = 64;
    settings.gi_probes_per_frame = 16;

    f: Render_Fixture;
    if !open_fixture(t, *f, settings) return;

    defer close_fixture(t, *f);

    build_basic_scene(f.game);

    for 1..3 frame(*f);

    // A still scene that would only gain from more probe updates is left alone with `refine` off.
    f.renderer.refine = false;
    drawn := f.renderer.stats.frames;
    next := f.renderer.gi.next_probe;

    for 1..80 frame(*f);

    expect_equal(f.renderer.stats.frames, drawn);
    expect_equal(f.renderer.gi.next_probe, next);

    // A change is still drawn, with the probes as they are.
    box := get(*f.game.world, Entity.{ 1, 1 }, Transform);

    expect(box != null);
    box.position.x += 0.5;
    frame(*f);
    expect_equal(f.renderer.stats.frames, drawn + 1);
    expect_equal(f.renderer.gi.next_probe, next);

    // The frames left alone did not count towards settling: refinement goes on.
    f.renderer.refine = true;

    for 1..3 frame(*f);

    expect_equal(f.renderer.stats.frames, drawn + 4);
    expect(!f.renderer.gi_settled);
} @test @needs(.GPU)

render_keeps_settled_probes_when_only_the_camera_moves :: (t: *Test) {
    settings := test_settings();
    settings.gi_max_probes = 64;
    settings.gi_probes_per_frame = 64;

    f: Render_Fixture;
    if !open_fixture(t, *f, settings) return;

    defer close_fixture(t, *f);

    build_basic_scene(f.game);

    for 1..80 frame(*f);

    drawn := f.renderer.stats.frames;
    traced := f.renderer.gi.frame;

    // The view changes, so it is drawn, with the light the probes already hold.
    camera := get(*f.game.world, main_camera(f.game), Transform);

    expect(camera != null);
    camera.position.x += 0.5;

    for 1..3 frame(*f);

    expect(f.renderer.stats.frames > drawn);
    expect_equal(f.renderer.gi.frame, traced);

    // A change of what the probes see traces them again: an object, a light, the sky.
    box := get(*f.game.world, Entity.{ 1, 1 }, Transform);

    box.position.x += 0.5;
    frame(*f);
    expect_equal(f.renderer.gi.frame, traced + 1);

    for 1..80 frame(*f);

    traced = f.renderer.gi.frame;
    f.renderer.settings.ambient *= 2;
    frame(*f);
    expect_equal(f.renderer.gi.frame, traced + 1);
} @test @needs(.GPU)

render_global_illumination_settles_in_a_still_scene :: (t: *Test) {
    settings := test_settings();
    settings.gi_max_probes = 64;
    settings.gi_probes_per_frame = 64;

    f: Render_Fixture;
    if !open_fixture(t, *f, settings) return;

    defer close_fixture(t, *f);

    build_basic_scene(f.game);

    // The probes keep tracing until each has been updated enough times, then frames are reused.
    for 1..80 frame(*f);

    expect(f.renderer.gi.total > 0);
    expect(f.renderer.stats.frames_reused > 0);
} @test @needs(.GPU)
