// What the UI draws on a GPU, offscreen: the texture pane shows its texture, binds are cached and released, images
// upload once, renderers share one GPU, and shapes, gradients and shadows cover their pixels. Run by
// tools/bindings/run_webgpu_native.py (`--test ui-gpu`), which provides wgpu-native; the tests that need no GPU are
// tests/gpu-view.jai and tests/shapes.jai.
//
// Exit codes: 0 passed, 1 a check failed, 77 no adapter here (CI decides whether that is fine). `fallback` as an
// argument asks for the fallback (software) adapter.

#import "Basic";
#import "Extensions/Linear";
#import "Window_Type";
#import "Extensions/UI";
#import "Extensions/WebGPU";
Raster :: #import "Extensions/Image";

adapter_options: WGPURequestAdapterOptions;
absent_window: Window_Type;

check :: (ok: bool, loc := #caller_location) {
    if ok return;

    print("FAIL %:%\n", loc.fully_pathed_filename, loc.line_number);
    exit(1);
}

check_equal :: (found: $T, wanted: T, loc := #caller_location) {
    if found == wanted return;

    print("FAIL %:%: found %, wanted %\n", loc.fully_pathed_filename, loc.line_number, found, wanted);
    exit(1);
}

check_pixel :: (image: Rendered_Image, x: int, y: int, wanted: [4] u8, loc := #caller_location) {
    found := pixel_at(image, x, y);

    if found[0] == wanted[0] && found[1] == wanted[1] && found[2] == wanted[2] && found[3] == wanted[3] return;

    print("FAIL %:%: pixel (%, %) is %, wanted %\n", loc.fully_pathed_filename, loc.line_number, x, y, found, wanted);
    exit(1);
}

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
    wgpuQueueWriteTexture(renderer.queue, *destination, pixels.data, cast(Native_Size) pixels.count, *layout, *desc.size);

    return texture, wgpuTextureCreateView(texture, null);
}

rgba :: (r: u8, g: u8, b: u8) -> [4] u8 {
    return .[r, g, b, 255];
}

pixel_at :: (image: Rendered_Image, x: int, y: int) -> [4] u8 {
    at := (y * image.width + x) * 4;
    return .[image.pixels[at], image.pixels[at + 1], image.pixels[at + 2], image.pixels[at + 3]];
}

offscreen_render_shows_the_texture :: () {
    renderer := create_offscreen_renderer(120, 80, *adapter_options);

    check(renderer != null);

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

    check_pixel(image, cx, cy, rgba(255, 0, 0));
    check_pixel(image, cast(int) pane.rect.x + 1, cast(int) pane.rect.y + 1, rgba(255, 0, 0));

    // Outside the pane, and just past its edges, the window colour shows: the quad is clipped to the pane.
    check_pixel(image, cast(int) pane.rect.x - 2, cy, rgba(0, 0, 255));
    check_pixel(image, cx, cast(int) (pane.rect.y + pane.rect.h) + 2, rgba(0, 0, 255));
    check_pixel(image, 119, 79, rgba(0, 0, 255));
}

texture_pane_is_clipped_by_its_container :: () {
    renderer := create_offscreen_renderer(100, 100, *adapter_options);

    check(renderer != null);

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

    check_pixel(image, 20, 20, rgba(0, 255, 0));
    check_pixel(image, 60, 20, rgba(0, 0, 0));
    check_pixel(image, 20, 60, rgba(0, 0, 0));
}

view_bind_groups_are_cached_and_released :: () {
    renderer := create_offscreen_renderer(64, 64, *adapter_options);

    check(renderer != null);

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
    check_equal(renderer.stats.encodes, 5);
    check_equal(renderer.stats.view_groups_created, 1);
    check_equal(renderer.stats.view_groups_released, 0);

    // The app swaps in a new texture: the old view's group goes, one for the new view appears.
    set(probe.view, second);
    frame(*ui);
    image := render_to_image(renderer, *ui, rgb(0, 0, 0));

    array_free(image.pixels);
    check_equal(renderer.stats.view_groups_created, 2);
    check_equal(renderer.stats.view_groups_released, 1);
}

cpu_images_upload_once :: () {
    renderer := create_offscreen_renderer(64, 64, *adapter_options);

    check(renderer != null);

    defer close(renderer);

    picture := Raster.make_image(2, 2, .RGBA8);

    defer Raster.free(*picture);

    for *picture.pixels it.* = 255;

    ui := headless(.{ width = 64, height = 64 });

    defer free(*ui);

    draw_image(*ui, .{ 0, 0, 32, 32 }, picture);

    for 0..3 {
        image := render_to_image(renderer, *ui, rgb(0, 0, 0));
        check_pixel(image, 8, 8, rgba(255, 255, 255));
        array_free(image.pixels);
    }

    check_equal(renderer.stats.image_uploads, 1);
    check_equal(renderer.stats.image_cache_hits, 3);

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

    check_pixel(image, 8, 8, rgba(0, 0, 255));
    array_free(image.pixels);
    check_equal(renderer.stats.image_uploads, 2);

    // Not drawing the image any more drops its texture.
    empty := headless(.{ width = 64, height = 64 });

    defer free(*empty);

    image = render_to_image(renderer, *empty, rgb(0, 0, 0));
    array_free(image.pixels);
    check_equal(renderer.stats.image_evictions, 1);
}

cpu_image_versions_skip_the_pixel_comparison :: () {
    renderer := create_offscreen_renderer(32, 32, *adapter_options);

    check(renderer != null);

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

    check_pixel(image, 4, 4, rgba(255, 255, 255));
    array_free(image.pixels);
    check_equal(renderer.stats.image_uploads, 1);
}

shared_gpu_serves_two_renderers :: () {
    gpu := create_gpu(absent_window, *adapter_options);

    check(gpu != null);

    defer close(gpu);

    first := create_offscreen_renderer(16, 16, null, gpu);
    second := create_offscreen_renderer(32, 32, null, gpu);

    check(first.device == gpu.device && second.device == gpu.device);
    check(first.queue == gpu.queue);
    check_equal(first.format, gpu.format);

    // Closing a renderer leaves the shared device usable.
    close(first);

    ui := headless(.{ width = 32, height = 32 });

    defer free(*ui);

    image := render_to_image(second, *ui, rgb(1, 2, 3));

    check_pixel(image, 0, 0, rgba(1, 2, 3));
    array_free(image.pixels);
    close(second);
}

// The pixels, when the machine has a GPU: white shapes on black, checked inside and outside.
shapes_cover_their_pixels :: () {
    renderer := create_offscreen_renderer(100, 100, *adapter_options);

    check(renderer != null);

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

    check(shape_lit(image, 25, 10));
    check(shape_dark(image, 25, 20));
    check(shape_lit(image, 15, 35));
    check(shape_dark(image, 38, 58));
    check(shape_lit(image, 75, 11));
    check(shape_dark(image, 75, 25));
    check(shape_lit(image, 25, 80));
    check(shape_dark(image, 25, 95));
    check(shape_lit(image, 75, 90));
    check(shape_dark(image, 75, 60));
    check(shape_lit(image, 73, 48));
    check(shape_dark(image, 83, 58));
    check(shape_lit(image, 60, 50));
    check(shape_dark(image, 60, 40));
}

gradients_and_shadows_cover_their_pixels :: () {
    renderer := create_offscreen_renderer(100, 100, *adapter_options);

    check(renderer != null);

    defer close(renderer);

    ui := headless(.{ width = 100, height = 100 });

    defer free(*ui);

    draw_rect_gradient(*ui, .{ 10, 10, 30, 30 }, rgb(255, 255, 255), rgb(0, 0, 0));
    draw_shadow(*ui, .{ 60, 30, 20, 20 }, 4, 12, rgb(255, 255, 255));
    draw_rect(*ui, .{ 60, 30, 20, 20 }, rgb(0, 0, 0), 4);

    image := render_to_image(renderer, *ui, rgb(0, 0, 0));

    defer array_free(image.pixels);

    // Top of the gradient is bright, bottom dark, and it falls evenly between.
    check(shape_pixel(image, 25, 11)[0] > 220);
    check(shape_pixel(image, 25, 38)[0] < 40);
    middle := shape_pixel(image, 25, 25)[0];

    check(middle > 90 && middle < 170);

    // The shadow is brightest at the rectangle's edge, fades with distance and is gone beyond its blur.
    near := shape_pixel(image, 58, 40)[0];
    far := shape_pixel(image, 50, 40)[0];

    check(near > far);
    check(near > 60);
    check(shape_pixel(image, 40, 40)[0] < 10);
    check_equal(shape_pixel(image, 70, 40)[0], 0);
}

shape_pixel :: (image: Rendered_Image, x: int, y: int) -> [4] u8 {
    at := (y * image.width + x) * 4;
    return .[image.pixels[at], image.pixels[at + 1], image.pixels[at + 2], image.pixels[at + 3]];
}

main :: () {
    for get_command_line_arguments() if it == "fallback" adapter_options.forceFallbackAdapter = xx true;

    // Distinguishes adapter absence from a failure to make the renderer.
    instance := wgpuCreateInstance(null);
    if !instance exit(1);

    adapter := webgpu_request_adapter(instance, *adapter_options);

    wgpuInstanceRelease(instance);

    if !adapter exit(77);

    wgpuAdapterRelease(adapter);

    offscreen_render_shows_the_texture();
    texture_pane_is_clipped_by_its_container();
    view_bind_groups_are_cached_and_released();
    cpu_images_upload_once();
    cpu_image_versions_skip_the_pixel_comparison();
    shared_gpu_serves_two_renderers();

    shapes_cover_their_pixels();
    gradients_and_shadows_cover_their_pixels();

    print("ok\n");
}
