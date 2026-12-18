// The texture pane: its display command, size callback and input, drawn offscreen on a shared GPU.
// The widgets need Window_Type, which has no wasm target.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Linear";
    #import "Input";
    #import "Extensions/Testing";
    #import "Extensions/UI";
    #import "Extensions/WebGPU";
    Raster :: #import "Extensions/Image";

    Pane_Probe :: struct {
        view: *Signal(WGPUTextureView);
        width: int;
        height: int;
        resizes: int;
        events: [..] Gpu_View_Event;
    }

    build_pane :: (probe: *Pane_Probe, style: Node_Style) -> *Node {
        return gpu_view(probe.view, .{
            style = style,
            on_resize = gpu_resize_handler(probe, (probe: *Pane_Probe, width: int, height: int) {
                probe.width = width;
                probe.height = height;
                probe.resizes += 1;
            }),
            on_input = gpu_input_handler(probe, (probe: *Pane_Probe, event: Gpu_View_Event) {
                array_add(*probe.events, event);
            }),
        });
    }

    // A texture of one colour on the renderer's device, which the UI shares with the app.
    solid_view :: (renderer: *Renderer, width: int, height: int, color: [4] u8) -> WGPUTexture, WGPUTextureView {
        desc: WGPUTextureDescriptor;
        desc.usage = .TextureBinding | .CopyDst;
        desc.dimension = ._2D;
        desc.size = .{ cast(u32) width, cast(u32) height, 1 };
        desc.format = .RGBA8Unorm;
        texture := wgpuDeviceCreateTexture(renderer.device, *desc);

        pixels: [..] u8;

        defer array_free(pixels);

        for 0..width * height - 1 for color array_add(*pixels, it);

        destination: WGPUTexelCopyTextureInfo;
        destination.texture = texture;
        destination.aspect = .All;
        layout: WGPUTexelCopyBufferLayout;
        layout.bytesPerRow = cast(u32) width * 4;
        layout.rowsPerImage = cast(u32) height;
        wgpuQueueWriteTexture(renderer.queue, *destination, pixels.data, cast(u64) pixels.count, *layout, *desc.size);

        return texture, wgpuTextureCreateView(texture, null);
    }

    rgba :: (r: u8, g: u8, b: u8) -> [4] u8 {
        return .[r, g, b, 255];
    }

    pixel_at :: (image: Rendered_Image, x: int, y: int) -> [4] u8 {
        at := (y * image.width + x) * 4;
        return .[image.pixels[at], image.pixels[at + 1], image.pixels[at + 2], image.pixels[at + 3]];
    }

    pane_records_one_gpu_view_command :: () {
        ui := headless(.{ width = 200, height = 100 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) 4096);

            for column(.{ padding = 10 }) {
                label("above");
                build_pane(probe, .{ width = 80, height = 40 });
            }
        });
        frame(*ui);

        found := 0;

        for cmd: ui.draw.cmds {
            if cmd.kind != .GPU_VIEW continue;

            found += 1;
            expect(cmd.view == cast(WGPUTextureView) 4096);
            expect_equal(cmd.rect.w, 80.0);
            expect_equal(cmd.rect.h, 40.0);
        }

        expect_equal(found, 1);

        // A new texture replaces the command's view and nothing else is laid out again.
        before := ui.stats.nodes_measured;

        set(probe.view, cast(WGPUTextureView) 8192);
        frame(*ui);

        for cmd: ui.draw.cmds if cmd.kind == .GPU_VIEW expect(cmd.view == cast(WGPUTextureView) 8192);

        expect_equal(ui.stats.nodes_measured, before);
    } @test

    pane_reports_its_size_in_pixels :: () {
        ui := headless(.{ width = 200, height = 100, scale = 2 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) null);

            for row() {
                build_pane(probe, .{ width = 50, height = 20 });
            }
        });
        frame(*ui);

        expect_equal(probe.resizes, 1);
        expect_equal(probe.width, 100);
        expect_equal(probe.height, 40);

        // The same layout again tells the app nothing.
        resize(*ui, 200, 100);
        frame(*ui);
        expect_equal(probe.resizes, 1);

        // A new window scale changes the pixel size, not the layout.
        set_scale(*ui.text, 3);
        resize(*ui, 200, 100);
        frame(*ui);
        expect_equal(probe.resizes, 2);
        expect_equal(probe.width, 150);
        expect_equal(probe.height, 60);
    } @test

    pane_forwards_pointer_and_keys :: () {
        ui := headless(.{ width = 200, height = 100, scale = 2 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) null);

            for row() {
                spacer(0);
                build_pane(probe, .{ width = 100, height = 60 });
            }
        });
        frame(*ui);

        pane := find_role(*ui, .CUSTOM);

        expect(pane != null);

        // Hover reports pane-local pixels (points times the scale).
        send_mouse_move(*ui, pane.rect.x + 10, pane.rect.y + 5);
        frame(*ui);
        expect_equal(probe.events.count, 1);
        expect(probe.events[0].kind == .MOVE);
        expect_equal(probe.events[0].x, 20.0);
        expect_equal(probe.events[0].y, 10.0);

        send_mouse_down(*ui);
        send_mouse_down(*ui, .RIGHT);
        send_mouse_move(*ui, pane.rect.x + 30, pane.rect.y + 5);
        frame(*ui);
        expect(probe.events[1].kind == .DOWN && probe.events[1].button == .LEFT);
        expect(probe.events[2].kind == .DOWN && probe.events[2].button == .RIGHT);
        expect(probe.events[3].kind == .MOVE);
        expect_equal(probe.events[3].dx, 40.0);

        // A held button captures the pointer: moves and the release arrive from outside the pane.
        send_mouse_move(*ui, 500, 400);
        send_mouse_up(*ui);
        send_mouse_up(*ui, .RIGHT);
        frame(*ui);
        expect_equal(probe.events.count, 7);
        expect(probe.events[4].kind == .MOVE);
        expect_equal(probe.events[4].x, (500 - pane.rect.x) * 2);
        expect(probe.events[5].kind == .UP && probe.events[5].button == .LEFT);
        expect(probe.events[6].kind == .UP && probe.events[6].button == .RIGHT);

        // Moves outside the pane with nothing held are not the pane's.
        send_mouse_move(*ui, 150, 90);
        frame(*ui);
        expect_equal(probe.events.count, 7);

        send_scroll(*ui, 0, 30);
        send_mouse_move(*ui, pane.rect.x + 1, pane.rect.y + 1);
        send_scroll(*ui, 0, 30);
        frame(*ui);
        wheels := 0;
        for probe.events if it.kind == .WHEEL wheels += 1;

        expect_equal(wheels, 1);

        // Keys and text go to the focused pane (the click focused it).
        count := probe.events.count;

        send_key(*ui, .ARROW_UP);
        send_text(*ui, "w");
        frame(*ui);
        expect_equal(probe.events.count, count + 2);
        expect(probe.events[count].kind == .KEY && probe.events[count].key == .ARROW_UP);
        expect(probe.events[count + 1].kind == .TEXT && probe.events[count + 1].character == #char "w");
    } @test

    offscreen_render_shows_the_texture :: () {
        renderer := create_offscreen_renderer(120, 80);

        if !renderer return;

        defer close(renderer);

        // The pane sits at 20,10 and is 60 by 40 points; the window is cleared to blue.
        texture, view := solid_view(renderer, 4, 4, rgba(255, 0, 0));

        defer wgpuTextureRelease(texture);
        defer wgpuTextureViewRelease(view);

        ui := headless(.{ width = 120, height = 80 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) null);

            for stack(.{ padding = 10 }) {
                for column(.{ padding = 10, align = .START }) {
                    build_pane(probe, .{ width = 60, height = 40 });
                }
            }
        });
        set(probe.view, view);
        frame(*ui);

        image := render_to_image(renderer, *ui, rgb(0, 0, 255));

        defer array_free(image.pixels);

        pane := find_role(*ui, .CUSTOM);
        cx := cast(int) (pane.rect.x + pane.rect.w / 2);
        cy := cast(int) (pane.rect.y + pane.rect.h / 2);

        expect_equal(pixel_at(image, cx, cy), rgba(255, 0, 0));
        expect_equal(pixel_at(image, cast(int) pane.rect.x + 1, cast(int) pane.rect.y + 1), rgba(255, 0, 0));

        // Outside the pane, and just past its edges, the window colour shows: the quad is clipped to the pane.
        expect_equal(pixel_at(image, cast(int) pane.rect.x - 2, cy), rgba(0, 0, 255));
        expect_equal(pixel_at(image, cx, cast(int) (pane.rect.y + pane.rect.h) + 2), rgba(0, 0, 255));
        expect_equal(pixel_at(image, 119, 79), rgba(0, 0, 255));
    } @test

    texture_pane_is_clipped_by_its_container :: () {
        renderer := create_offscreen_renderer(100, 100);

        if !renderer return;

        defer close(renderer);

        texture, view := solid_view(renderer, 2, 2, rgba(0, 255, 0));

        defer wgpuTextureRelease(texture);
        defer wgpuTextureViewRelease(view);

        ui := headless(.{ width = 100, height = 100 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        // A 40 by 40 clipping box holds a 90 by 90 pane.
        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) null);

            for column(.{ align = .START, justify = .START }) {
                for column(.{ width = 40, height = 40, clip = true, align = .START, justify = .START }) {
                    build_pane(probe, .{ width = 90, height = 90 });
                }
            }
        });
        set(probe.view, view);
        frame(*ui);

        image := render_to_image(renderer, *ui, rgb(0, 0, 0));

        defer array_free(image.pixels);

        expect_equal(pixel_at(image, 20, 20), rgba(0, 255, 0));
        expect_equal(pixel_at(image, 60, 20), rgba(0, 0, 0));
        expect_equal(pixel_at(image, 20, 60), rgba(0, 0, 0));
    } @test

    view_bind_groups_are_cached_and_released :: () {
        renderer := create_offscreen_renderer(64, 64);

        if !renderer return;

        defer close(renderer);

        first_texture, first := solid_view(renderer, 2, 2, rgba(255, 0, 0));
        second_texture, second := solid_view(renderer, 2, 2, rgba(0, 255, 0));

        defer {
            wgpuTextureViewRelease(first);
            wgpuTextureRelease(first_texture);
            wgpuTextureViewRelease(second);
            wgpuTextureRelease(second_texture);
        }

        ui := headless(.{ width = 64, height = 64 });

        defer free(*ui);

        probe: Pane_Probe;

        defer array_free(probe.events);

        mount(*ui, *probe, (probe: *Pane_Probe) {
            probe.view = signal(cast(WGPUTextureView) null);

            for column() {
                build_pane(probe, .{ width = 32, height = 32 });
            }
        });
        set(probe.view, first);
        frame(*ui);

        for 0..4 {
            image := render_to_image(renderer, *ui, rgb(0, 0, 0));
            array_free(image.pixels);
        }

        // Five frames, one bind group.
        expect_equal(renderer.stats.encodes, 5);
        expect_equal(renderer.stats.view_groups_created, 1);
        expect_equal(renderer.stats.view_groups_released, 0);

        // The app swaps in a new texture: the old view's group goes, one for the new view appears.
        set(probe.view, second);
        frame(*ui);
        image := render_to_image(renderer, *ui, rgb(0, 0, 0));

        array_free(image.pixels);
        expect_equal(renderer.stats.view_groups_created, 2);
        expect_equal(renderer.stats.view_groups_released, 1);
    } @test

    cpu_images_upload_once :: () {
        renderer := create_offscreen_renderer(64, 64);

        if !renderer return;

        defer close(renderer);

        picture := Raster.make_image(2, 2, .RGBA8);

        defer Raster.free(*picture);

        for *picture.pixels it.* = 255;

        ui := headless(.{ width = 64, height = 64 });

        defer free(*ui);

        draw_image(*ui, .{ 0, 0, 32, 32 }, picture);

        for 0..3 {
            image := render_to_image(renderer, *ui, rgb(0, 0, 0));
            expect_equal(pixel_at(image, 8, 8), rgba(255, 255, 255));
            array_free(image.pixels);
        }

        expect_equal(renderer.stats.image_uploads, 1);
        expect_equal(renderer.stats.image_cache_hits, 3);

        // Changing the pixels in place uploads again, and shows the new colour.
        picture.pixels[0] = 0;
        picture.pixels[1] = 0;
        picture.pixels[2] = 0;

        for 0..picture.pixels.count / 4 - 1 {
            picture.pixels[it * 4] = 0;
            picture.pixels[it * 4 + 1] = 0;
            picture.pixels[it * 4 + 2] = 255;
        }

        image := render_to_image(renderer, *ui, rgb(0, 0, 0));

        expect_equal(pixel_at(image, 8, 8), rgba(0, 0, 255));
        array_free(image.pixels);
        expect_equal(renderer.stats.image_uploads, 2);

        // Not drawing the image any more drops its texture.
        empty := headless(.{ width = 64, height = 64 });

        defer free(*empty);

        image = render_to_image(renderer, *empty, rgb(0, 0, 0));
        array_free(image.pixels);
        expect_equal(renderer.stats.image_evictions, 1);
    } @test

    cpu_image_versions_skip_the_pixel_comparison :: () {
        renderer := create_offscreen_renderer(32, 32);

        if !renderer return;

        defer close(renderer);

        picture := Raster.make_image(1, 1, .RGBA8);

        defer Raster.free(*picture);

        for 0..3 picture.pixels[it] = 255;

        ui := headless(.{ width = 32, height = 32 });

        defer free(*ui);

        draw_image(*ui, .{ 0, 0, 16, 16 }, picture, 7);

        for 0..2 {
            image := render_to_image(renderer, *ui, rgb(0, 0, 0));
            array_free(image.pixels);
        }

        picture.pixels[0] = 0; // the app did not bump the version, so the GPU copy stands
        image := render_to_image(renderer, *ui, rgb(0, 0, 0));

        expect_equal(pixel_at(image, 4, 4), rgba(255, 255, 255));
        array_free(image.pixels);
        expect_equal(renderer.stats.image_uploads, 1);
    } @test

    shared_gpu_serves_two_renderers :: () {
        gpu := create_gpu();

        if !gpu return;

        defer close(gpu);

        first := create_offscreen_renderer(16, 16, null, gpu);
        second := create_offscreen_renderer(32, 32, null, gpu);

        expect(first.device == gpu.device && second.device == gpu.device);
        expect(first.queue == gpu.queue);
        expect_equal(first.format, gpu.format);

        // Closing a renderer leaves the shared device usable.
        close(first);

        ui := headless(.{ width = 32, height = 32 });

        defer free(*ui);

        image := render_to_image(second, *ui, rgb(1, 2, 3));

        expect_equal(pixel_at(image, 0, 0), rgba(1, 2, 3));
        array_free(image.pixels);
        close(second);
    } @test
}
