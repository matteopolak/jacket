// Vector shapes: the commands they record. The pixels they cover are tests/driven/gpu.jai.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Extensions/Testing";
    #import "Extensions/UI";

    first :: (points: [] Vec2, count: int) -> [] Vec2 {
        view: [] Vec2;
        view.count = count;
        view.data = points.data;
        return view;
    }

    lines_record_one_command_with_padded_bounds :: () {
        ui := headless();

        defer free(*ui);

        draw_line(*ui, .{ 10, 10 }, .{ 50, 30 }, 4, rgb(255, 255, 255));
        expect_equal(ui.draw.cmds.count, 1);
        expect(ui.draw.cmds[0].kind == .LINE);
        expect_equal(ui.draw.cmds[0].radius, 2.0);
        expect_equal(ui.draw.cmds[0].rect.x, 7.0);
        expect_equal(ui.draw.cmds[0].rect.w, 46.0);

        draw_line(*ui, .{ 0, 0 }, .{ 5, 5 }, 0, rgb(255, 255, 255));
        draw_line(*ui, .{ 0, 0 }, .{ 5, 5 }, 2, rgb(255, 255, 255, 0));
        expect_equal(ui.draw.cmds.count, 1);
    } @test

    polylines_join_every_segment :: () {
        ui := headless();

        defer free(*ui);

        corners: [4] Vec2 = .[.{ 0, 0 }, .{ 10, 0 }, .{ 10, 10 }, .{ 0, 10 }];

        draw_polyline(*ui, corners, 1, rgb(255, 255, 255));
        expect_equal(ui.draw.cmds.count, 3);
        draw_polyline(*ui, corners, 1, rgb(255, 255, 255), closed = true);
        expect_equal(ui.draw.cmds.count, 7);
        draw_polyline(*ui, first(corners, 1), 1, rgb(255, 255, 255));
        expect_equal(ui.draw.cmds.count, 7);
    } @test

    polygons_pack_vertices_in_chunks_of_eight :: () {
        ui := headless();

        defer free(*ui);

        ring: [10] Vec2;
        for 0..9 ring[it] = .{ 50 + 20 * cos(it * TAU / 10), 50 + 20 * sin(it * TAU / 10) };

        draw_polygon(*ui, ring, rgb(0, 255, 0));
        expect_equal(ui.draw.cmds.count, 3);
        expect(ui.draw.cmds[0].kind == .POLYGON);
        expect_equal(ui.draw.cmds[0].radius, 10.0);
        expect(ui.draw.cmds[1].kind == .POLYGON_DATA && ui.draw.cmds[2].kind == .POLYGON_DATA);

        // A triangle and a degenerate one.
        draw_triangle(*ui, .{ 0, 0 }, .{ 10, 0 }, .{ 0, 10 }, rgb(1, 2, 3));
        expect_equal(ui.draw.cmds.count, 5);
        draw_triangle(*ui, .{ 0, 0 }, .{ 10, 0 }, .{ 20, 0 }, rgb(1, 2, 3));
        draw_polygon(*ui, first(ring, 2), rgb(1, 2, 3));
        expect_equal(ui.draw.cmds.count, 5);
    } @test

    opposite_windings_are_stored_with_one_winding :: () {
        ui := headless();

        defer free(*ui);

        draw_triangle(*ui, .{ 0, 0 }, .{ 10, 0 }, .{ 0, 10 }, rgb(1, 2, 3));
        draw_triangle(*ui, .{ 0, 0 }, .{ 0, 10 }, .{ 10, 0 }, rgb(1, 2, 3));

        // The second goes in reversed: (10, 0), (0, 10), (0, 0).
        expect_equal(ui.draw.cmds[1].rect.x, 0.0);
        expect_equal(ui.draw.cmds[1].rect.w, 10.0);
        expect_equal(ui.draw.cmds[3].rect.x, 10.0);
        expect_equal(ui.draw.cmds[3].rect.h, 10.0);
    } @test

    circles_ellipses_and_arcs :: () {
        ui := headless();

        defer free(*ui);

        draw_circle(*ui, .{ 20, 20 }, 8, rgb(255, 255, 0));
        draw_circle_outline(*ui, .{ 20, 20 }, 8, 2, rgb(255, 255, 0));
        draw_ellipse(*ui, .{ 30, 20 }, 20, 10, rgb(0, 255, 255));
        draw_ellipse(*ui, .{ 30, 20 }, 0, 10, rgb(0, 255, 255));
        draw_arc(*ui, .{ 30, 30 }, 20, 0, PI, 2, rgb(255, 255, 255));
        draw_arc(*ui, .{ 30, 30 }, 20, 0, 0, 2, rgb(255, 255, 255));
        expect_equal(ui.draw.cmds.count, 4);
        expect(ui.draw.cmds[2].kind == .ELLIPSE && ui.draw.cmds[3].kind == .ARC);
    } @test

    shapes_are_clipped_like_other_commands :: () {
        ui := headless();

        defer free(*ui);

        push_clip(*ui, .{ 0, 0, 10, 10 });
        draw_line(*ui, .{ 0, 0 }, .{ 50, 50 }, 3, rgb(255, 255, 255));
        pop_clip(*ui);
        expect(ui.draw.cmds[0].kind == .CLIP && ui.draw.cmds[1].kind == .LINE);
    } @test

    gradients_and_shadows_record_commands :: () {
        ui := headless();

        defer free(*ui);

        draw_shadow(*ui, .{ 20, 20, 100, 60 }, 8, 16, rgb(0, 0, 0, 120), offset_y = 6);
        draw_shadow(*ui, .{ 20, 20, 100, 60 }, 8, 0, rgb(0, 0, 0, 120));
        draw_shadow(*ui, .{ 20, 20, 100, 60 }, 8, 16, rgb(0, 0, 0, 0));
        expect_equal(ui.draw.cmds.count, 1);

        shadow := ui.draw.cmds[0];

        expect(shadow.kind == .SHADOW);
        // The shape is moved down by the offset; the covered area also holds the fade.
        expect_equal(shadow.uv.y, 26.0);
        expect(shadow.rect.x < 20 - 16 && shadow.rect.y < 26 - 16);

        draw_rect_gradient(*ui, .{ 0, 0, 80, 24 }, rgb(255, 0, 0), rgb(0, 0, 255), angle = 1.0, radius = 4);
        expect(ui.draw.cmds[1].kind == .GRADIENT);
        expect_equal(ui.draw.cmds[1].uv.x, 1.0);
        expect_equal(ui.draw.cmds[1].color2.b, 1.0);
    } @test

}
