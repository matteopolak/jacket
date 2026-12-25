#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    Image :: #import "Extensions/Image";

    rgba_images_record_borrowed_pixels :: (t: *Test) {
        ui := headless(.{ width = 32, height = 24 });

        defer free(*ui);
        picture := Image.make_image(2, 1, .RGBA8);

        defer Image.free(*picture);
        draw_image(*ui, .{ 0, 0, 20, 10 }, picture);
        assert(ui.draw.cmds.count == 1 && ui.draw.cmds[0].kind == .IMAGE);
        draw_image(*ui, .{ 0, 0, 0, 10 }, picture);
        assert(ui.draw.cmds.count == 1);
        assert(ui.draw.cmds[0].image.pixels.data == picture.pixels.data);
    } @test

    // An image a node paints fades with the node, as its other commands do.
    opacity_fades_a_painted_image :: (t: *Test) {
        ui := headless(.{ width = 32, height = 24 });

        defer free(*ui);
        picture := Image.make_image(2, 1, .RGBA8);

        defer Image.free(*picture);
        mount(*ui, *picture, (image: *Image.Image) {
            for column(.{ opacity = 0.5 }) {
                node := widget(.LEAF, .ICON, .{ width = 16, height = 8 });
                node.paint_data = image;
                node.paint = (ui: *UI_State, node: *Node) {
                    draw_image(ui, node.rect, (cast(*Image.Image) node.paint_data).*);
                };
            }
        });
        frame(*ui);

        drawn := 0;

        for ui.draw.cmds if it.kind == .IMAGE {
            expect_equal(it.color.a, 0.5);
            drawn += 1;
        }

        expect_equal(drawn, 1);
    } @test
}
