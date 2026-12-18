// Vector shapes: the commands they record and, where a GPU exists, the pixels they cover.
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

    // The pixels, when the machine has a GPU: white shapes on black, checked inside and outside.
    shapes_cover_their_pixels :: () {
        renderer := create_offscreen_renderer(100, 100);

        if !renderer return;

        defer close(renderer);

        ui := headless(.{ width = 100, height = 100 });

        defer free(*ui);

        white := rgb(255, 255, 255);

        draw_line(*ui, .{ 10, 10 }, .{ 40, 10 }, 4, white);
        draw_triangle(*ui, .{ 10, 30 }, .{ 40, 30 }, .{ 10, 60 }, white);
        draw_circle_outline(*ui, .{ 75, 25 }, 15, 3, white);
        draw_ellipse(*ui, .{ 25, 80 }, 20, 10, white);
        draw_arc(*ui, .{ 75, 75 }, 15, 0, PI, 3, white);

        draw_triangle(*ui, .{ 70, 45 }, .{ 70, 60 }, .{ 85, 45 }, white);

        ring: [10] Vec2;
        for 0..9 ring[it] = .{ 60 + 6 * cos(it * 2 * PI / 10), 50 + 6 * sin(it * 2 * PI / 10) };

        draw_polygon(*ui, ring, white);

        image := render_to_image(renderer, *ui, rgb(0, 0, 0));

        defer array_free(image.pixels);

        shape_lit :: (image: Rendered_Image, x: int, y: int) -> bool {
            return shape_pixel(image, x, y)[0] > 200;
        }

        shape_dark :: (image: Rendered_Image, x: int, y: int) -> bool {
            return shape_pixel(image, x, y)[0] < 40;
        }

        expect(shape_lit(image, 25, 10));
        expect(shape_dark(image, 25, 20));
        expect(shape_lit(image, 15, 35));
        expect(shape_dark(image, 38, 58));
        expect(shape_lit(image, 75, 11));
        expect(shape_dark(image, 75, 25));
        expect(shape_lit(image, 25, 80));
        expect(shape_dark(image, 25, 95));
        expect(shape_lit(image, 75, 90));
        expect(shape_dark(image, 75, 60));
        expect(shape_lit(image, 73, 48));
        expect(shape_dark(image, 83, 58));
        expect(shape_lit(image, 60, 50));
        expect(shape_dark(image, 60, 40));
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

    gradients_and_shadows_cover_their_pixels :: () {
        renderer := create_offscreen_renderer(100, 100);

        if !renderer return;

        defer close(renderer);

        ui := headless(.{ width = 100, height = 100 });

        defer free(*ui);

        draw_rect_gradient(*ui, .{ 10, 10, 30, 30 }, rgb(255, 255, 255), rgb(0, 0, 0));
        draw_shadow(*ui, .{ 60, 30, 20, 20 }, 4, 12, rgb(255, 255, 255));
        draw_rect(*ui, .{ 60, 30, 20, 20 }, rgb(0, 0, 0), 4);

        image := render_to_image(renderer, *ui, rgb(0, 0, 0));

        defer array_free(image.pixels);

        // Top of the gradient is bright, bottom dark, and it falls evenly between.
        expect(shape_pixel(image, 25, 11)[0] > 220);
        expect(shape_pixel(image, 25, 38)[0] < 40);
        middle := shape_pixel(image, 25, 25)[0];

        expect(middle > 90 && middle < 170);

        // The shadow is brightest at the rectangle's edge, fades with distance and is gone beyond its blur.
        near := shape_pixel(image, 58, 40)[0];
        far := shape_pixel(image, 50, 40)[0];

        expect(near > far);
        expect(near > 60);
        expect(shape_pixel(image, 40, 40)[0] < 10);
        expect_equal(shape_pixel(image, 70, 40)[0], 0);
    } @test

    shape_pixel :: (image: Rendered_Image, x: int, y: int) -> [4] u8 {
        at := (y * image.width + x) * 4;
        return .[image.pixels[at], image.pixels[at + 1], image.pixels[at + 2], image.pixels[at + 3]];
    }
}
