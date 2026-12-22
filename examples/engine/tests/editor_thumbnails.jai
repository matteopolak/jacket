// Asset pictures: a texture's from its pixels without a GPU, a mesh's and a material's through the
// preview renderer on a GPU, redone when the asset changes and dropped with the cache.

#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import "Extensions/UI";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../editor";

thumbnails_show_textures_without_a_gpu :: (t: *Test) {
    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := create_editor(game, null, null, .{ demo_scene = false });

    defer close_editor(ed);

    // A 2 by 1 texture: red and half-transparent blue.
    texture: Texture;
    texture.width = 2;
    texture.height = 1;
    texture.format = .RGBA8;
    array_add(*texture.pixels, 255, 0, 0, 255, 0, 0, 255, 128);
    handle := add(*game.assets.textures, texture, "two");

    entry := thumbnail_for(ed, asset_type(Texture), handle.index, handle.generation);

    expect(entry != null && !entry.ready);
    expect(thumbnail_tick(ed));
    entry = thumbnail_for(ed, asset_type(Texture), handle.index, handle.generation);
    expect(entry.ready);

    pixel_at :: (entry: *Thumbnail, x: int, y: int) -> u8, u8, u8 {
        i := (y * THUMBNAIL_SIZE + x) * 4;
        return entry.image.pixels[i], entry.image.pixels[i + 1], entry.image.pixels[i + 2];
    }

    // Wider than tall: centred, with the checkerboard above and below.
    r, g, b := pixel_at(entry, 10, THUMBNAIL_SIZE / 2);

    expect(r == 255 && g == 0 && b == 0);
    r, g, b = pixel_at(entry, THUMBNAIL_SIZE - 10, THUMBNAIL_SIZE / 2);
    expect(r < 80 && b > 128); // blue over the grey checker
    r, g, b = pixel_at(entry, 10, 2);
    expect(r == g && g == b);

    // Nothing to redo until the texture changes.
    expect(!thumbnail_tick(ed));
    serial := entry.serial;

    touch(*game.assets.textures, handle);
    thumbnail_for(ed, asset_type(Texture), handle.index, handle.generation);
    expect(thumbnail_tick(ed));
    expect(entry.serial != serial);

    // Meshes need the GPU: without one they wait, showing an icon.
    mesh := add_mesh(*game.assets, make_box());

    entry = thumbnail_for(ed, asset_type(Mesh), mesh.index, mesh.generation);
    expect(!thumbnail_tick(ed));
    expect(!entry.ready);

    // A removed asset has no picture.
    remove_asset(*game.assets.textures, handle);
    expect(thumbnail_for(ed, asset_type(Texture), handle.index, handle.generation) == null);
} @test

thumbnails_render_meshes_and_materials :: (t: *Test) {
    gpu := create_gpu();
    if !gpu {
        fail(t, "no WebGPU adapter: `--needs gpu` is for runs that have one (Mesa lavapipe on Linux, WARP on Windows, Metal on a Mac)");
        return;
    }

    defer close(gpu);

    game := create_game(.{ window = false, threads = 0 });

    defer destroy_game(game);
    ed := create_editor(game, null, gpu, .{ demo_scene = false });

    defer close_editor(ed);

    mesh := add_mesh(*game.assets, make_box());
    red := add_material(*game.assets, .{ base_color = .{ 0.9, 0.1, 0.1, 1 } });

    box := thumbnail_for(ed, asset_type(Mesh), mesh.index, mesh.generation);
    ball := thumbnail_for(ed, asset_type(Material), red.index, red.generation);

    expect(thumbnail_tick(ed));
    expect(thumbnail_tick(ed));
    box = thumbnail_for(ed, asset_type(Mesh), mesh.index, mesh.generation);
    ball = thumbnail_for(ed, asset_type(Material), red.index, red.generation);
    expect(box.ready && ball.ready);
    expect_equal(ed.thumbnails.rendered, 2);

    center :: (entry: *Thumbnail) -> int, int, int {
        i := (THUMBNAIL_SIZE / 2 * THUMBNAIL_SIZE + THUMBNAIL_SIZE / 2) * 4;
        return entry.image.pixels[i], entry.image.pixels[i + 1], entry.image.pixels[i + 2];
    }

    // The sphere in the middle is red; the box is grey.
    r, g, b := center(ball);

    expect(r > g * 2 && r > b * 2);
    r, g, b = center(box);
    expect(abs(r - g) < 30 && abs(g - b) < 40 && r > 30);

    // The preview scene keeps only its lights between pictures.
    expect_equal(ed.thumbnails.game.assets.meshes.live, 0);
    expect_equal(ed.thumbnails.game.assets.materials.live, 0);
} @test @needs(.GPU)
