#import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Base64";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

Assets_Img :: #import "Extensions/Image";
Assets_Fs :: #import "Extensions/File";
Assets_Files :: #import "File";

// A fresh empty folder for one test, below the system's temp folder.
assets_test_folder :: (name: string) -> string {
    path := scratch_path(tprint("jacket-engine-%-%", Scratch_System.process_id(), name));

    Assets_Fs.remove_tree(path);
    failure := Assets_Fs.make_dir(path, parents = true);

    assert(!Assets_Fs.failed(failure));

    return path;
}

assets_solid_png :: (r: u8, g: u8, b: u8) -> [] u8 {
    image := Assets_Img.make_image(2, 2, .RGBA8);

    defer Assets_Img.free(*image);

    for 0..3 {
        image.pixels[it * 4] = r;
        image.pixels[it * 4 + 1] = g;
        image.pixels[it * 4 + 2] = b;
        image.pixels[it * 4 + 3] = 255;
    }

    png, error := Assets_Img.encode_image(image, .PNG);

    assert(error.kind == .NONE);

    return png;
}

assets_texture_loads_and_hot_reloads :: (t: *Test) {
    folder := assets_test_folder("texture");

    defer Assets_Fs.remove_tree(folder);
    file := tprint("%/color.png", folder);

    png := assets_solid_png(255, 0, 0);

    assert(Assets_Files.write_entire_file(file, cast(string) png));
    array_free(png);
    Assets_Fs.set_modified(file, 1_000_000_000 * 1_000_000_000);

    game := create_game(.{ window = false, threads = 0, asset_root = folder });

    defer destroy_game(game);
    assets := *game.assets;

    handle := load_texture(assets, "color.png");

    assert(is_valid(handle));
    texture := get(*assets.textures, handle);

    assert(texture.width == 2 && texture.height == 2 && texture.format == .RGBA8_SRGB);
    assert(texture.pixels[0] == 255 && texture.pixels[1] == 0 && texture.pixels[2] == 0);
    assert(assets.textures.sources[handle.index].path == "color.png");
    assert(find(*assets.textures, "color.png") == handle);
    before := version(*assets.textures, handle);

    // Nothing changed: one file looked at, nothing reloaded.
    assert(poll_hot_reload(game) == 0);
    assert(assets.reload_checks == 1 && assets.reloads == 0);
    assert(version(*assets.textures, handle) == before);

    // Change the file's pixels and time: the same handle sees the new pixels and a new version.
    png = assets_solid_png(0, 0, 255);
    assert(Assets_Files.write_entire_file(file, cast(string) png));
    array_free(png);
    Assets_Fs.set_modified(file, 1_000_000_001 * 1_000_000_000);

    assert(poll_hot_reload(game) == 1);
    assert(assets.reloads == 1);
    texture = get(*assets.textures, handle);
    assert(texture.pixels[0] == 0 && texture.pixels[2] == 255);
    assert(version(*assets.textures, handle) == before + 1);

    // Loading again updates in place rather than adding a second texture.
    again := load_texture(assets, "color.png");

    assert(again == handle && assets.textures.live == 1);

    assert(poll_hot_reload(game) == 0);

    // A texture loaded as data stays data after a reload.
    data := load_texture(assets, "color.png", srgb = false);

    assert(data == handle && get(*assets.textures, data).format == .RGBA8);
} @test

assets_hot_reload_system_polls_every_n_frames :: (t: *Test) {
    folder := assets_test_folder("reload-system");

    defer Assets_Fs.remove_tree(folder);
    file := tprint("%/a.png", folder);

    png := assets_solid_png(1, 2, 3);

    assert(Assets_Files.write_entire_file(file, cast(string) png));
    array_free(png);
    Assets_Fs.set_modified(file, 1_000_000_000 * 1_000_000_000);

    game := create_game(.{ window = false, threads = 0, asset_root = folder });

    defer destroy_game(game);
    handle := load_texture(*game.assets, "a.png");

    enable_hot_reload(game, 4);

    png = assets_solid_png(9, 9, 9);
    assert(Assets_Files.write_entire_file(file, cast(string) png));
    array_free(png);
    Assets_Fs.set_modified(file, 1_000_000_001 * 1_000_000_000);

    for 1..3 tick(game, 1.0 / 60);

    assert(game.assets.reloads == 0);
    tick(game, 1.0 / 60); // frame 4
    assert(game.assets.reloads == 1);
    assert(get(*game.assets.textures, handle).pixels[0] == 9);
} @test

// Float bytes of a glTF buffer.
assets_put_floats :: (bytes: *[..] u8, values: ..float) {
    for values {
        value := it;
        raw := cast(*u8) *value;
        for 0..3 array_add(bytes, raw[it]);
    }
}

assets_tiny_gltf :: (with_texture: bool) -> string {
    bytes: [..] u8;
    bytes.allocator = temp;
    assets_put_floats(*bytes, 0, 0, 0, 1, 0, 0, 0, 1, 0); // positions: a right triangle in xy
    assets_put_floats(*bytes, 0, 0, 1, 0, 0, 1); // uvs
    array_add(*bytes, 0, 0, 1, 0, 2, 0, 0, 0); // indices 0 1 2, padded
    assert(bytes.count == 68);
    buffer := base64_encode(string.{ bytes.count, bytes.data },, temp);

    texture_json := "";
    texture_ref := "";

    if with_texture {
        png := assets_solid_png(10, 200, 30);
        texture_json = tprint(",\"images\":[{\"uri\":\"data:image/png;base64,%\"}],\"textures\":[{\"source\":0}]", base64_encode(cast(string) png,, temp));
        texture_ref = ",\"baseColorTexture\":{\"index\":0}";
        array_free(png);
    }

    return tprint(#string END
{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
"nodes":[{"name":"parent","translation":[1,2,3],"children":[1]},{"name":"child","mesh":0,"scale":[2,2,2]}],
"meshes":[{"name":"tri","primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":2,"material":0}]}],
"materials":[{"name":"red","pbrMetallicRoughness":{"baseColorFactor":[1,0,0,1],"metallicFactor":0.25,"roughnessFactor":0.75%},
"emissiveFactor":[0.1,0.2,0.3],"alphaMode":"MASK","alphaCutoff":0.4,"doubleSided":true}]%,
"buffers":[{"byteLength":68,"uri":"data:application/octet-stream;base64,%"}],
"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":24},{"buffer":0,"byteOffset":60,"byteLength":6}],
"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"},{"bufferView":2,"componentType":5123,"count":3,"type":"SCALAR"}]}
END, texture_ref, texture_json, buffer);
}

assets_gltf_loads_and_instantiates :: (t: *Test) {
    folder := assets_test_folder("gltf");

    defer Assets_Fs.remove_tree(folder);
    assert(Assets_Files.write_entire_file(tprint("%/tiny.gltf", folder), assets_tiny_gltf(true)));

    game := create_game(.{ window = false, threads = 0, asset_root = folder });

    defer destroy_game(game);
    model := load_gltf(game, "tiny.gltf");

    defer free_model(*model);
    assert(model.ok);
    assert(model.nodes.count == 2 && model.roots.count == 1 && model.roots[0] == 0);
    assert(model.meshes.count == 1 && model.primitives.count == 1 && model.materials.count == 1);

    // Mesh: positions, uvs, computed normals and tangents.
    part := model.primitives[0];
    mesh := get(*game.assets.meshes, part.mesh);

    assert(mesh.vertices.count == 3 && mesh.indices.count == 3);
    assert(approx_equal(mesh.vertices[1].position, Vec3.{ 1, 0, 0 }, 0.0001));
    assert(approx_equal(mesh.vertices[2].uv.y, 1, 0.0001));
    assert(approx_equal(mesh.vertices[0].normal, Vec3.{ 0, 0, 1 }, 0.0001));
    assert(approx_equal(mesh.vertices[0].tangent.x, 1, 0.0001) && mesh.vertices[0].tangent.w != 0);
    assert(mesh.skin.count == 0);
    assert(approx_equal(mesh.bounds.max, Vec3.{ 1, 1, 0 }, 0.0001));

    // Material: factors, alpha, emissive and the embedded texture (colour data is sRGB).
    material := get(*game.assets.materials, part.material);

    assert(material.base_color.r == 1 && material.base_color.g == 0);
    assert(approx_equal(material.metallic, 0.25, 0.0001) && approx_equal(material.roughness, 0.75, 0.0001));
    assert(approx_equal(material.emissive.r, 0.1, 0.0001) && approx_equal(material.emissive.g, 0.2, 0.0001) && approx_equal(material.emissive.b, 0.3, 0.0001));
    assert(material.alpha_mode == .MASK && approx_equal(material.alpha_cutoff, 0.4, 0.0001) && material.double_sided);
    texture := get(*game.assets.textures, material.base_color_texture);

    assert(texture != null && texture.format == .RGBA8_SRGB && texture.pixels[1] == 200);

    // Entities: a root, the parent node, and its child carrying the renderer.
    root := instantiate_model(game, model, .{ position = Vec3.{ 10, 0, 0 } });

    assert(is_valid(root));
    assert(entity_count(*game.world) == 3);
    parent := find_entity(*game.world, "parent");
    child := find_entity(*game.world, "child");

    assert(is_valid(parent) && is_valid(child));
    assert(parent_of(*game.world, parent) == root && parent_of(*game.world, child) == parent);
    renderer := get(*game.world, child, Mesh_Renderer);

    assert(renderer != null && renderer.mesh == part.mesh && renderer.material == part.material);
    assert(!has(*game.world, parent, Mesh_Renderer));
    assert(approx_equal(get(*game.world, child, Transform).scale, Vec3.{ 2, 2, 2 }, 0.0001));
    tick(game, 1.0 / 60);
    assert(approx_equal(world_position(*game.world, child), Vec3.{ 11, 2, 3 }, 0.0001));

    // Loading again updates the same assets in place.
    meshes_before := game.assets.meshes.live;
    version_before := version(*game.assets.meshes, part.mesh);
    second := load_gltf(game, "tiny.gltf");

    defer free_model(*second);
    assert(second.ok && second.primitives[0].mesh == part.mesh);
    assert(game.assets.meshes.live == meshes_before);
    assert(version(*game.assets.meshes, part.mesh) == version_before + 1);

    // A model unloads cleanly.
    unload_model(*game.assets, *second);
    assert(get(*game.assets.meshes, part.mesh) == null);
} @test

assets_gltf_hot_reloads :: (t: *Test) {
    folder := assets_test_folder("gltf-reload");

    defer Assets_Fs.remove_tree(folder);
    file := tprint("%/tiny.gltf", folder);

    assert(Assets_Files.write_entire_file(file, assets_tiny_gltf(false)));
    Assets_Fs.set_modified(file, 1_000_000_000 * 1_000_000_000);

    game := create_game(.{ window = false, threads = 0, asset_root = folder });

    defer destroy_game(game);
    model := load_gltf(game, "tiny.gltf");

    defer free_model(*model);
    assert(model.ok);
    mesh := model.primitives[0].mesh;
    before := version(*game.assets.meshes, mesh);

    assert(poll_hot_reload(game) == 0);

    // Edit: the material's colour changes.
    text, _ := replace(assets_tiny_gltf(false), "\"baseColorFactor\":[1,0,0,1]", "\"baseColorFactor\":[0,1,0,1]",, temp);

    assert(Assets_Files.write_entire_file(file, text));
    Assets_Fs.set_modified(file, 1_000_000_001 * 1_000_000_000);

    assert(poll_hot_reload(game) == 1);
    material := get(*game.assets.materials, model.primitives[0].material);

    assert(material.base_color.g == 1 && material.base_color.r == 0);
    assert(version(*game.assets.meshes, mesh) == before + 1);
    assert(game.assets.meshes.live == 1);
} @test

assets_gltf_rejects_bad_files :: (t: *Test) {
    folder := assets_test_folder("gltf-bad");

    defer Assets_Fs.remove_tree(folder);
    assert(Assets_Files.write_entire_file(tprint("%/bad.gltf", folder), "{ not json"));

    game := create_game(.{ window = false, threads = 0, asset_root = folder });

    defer destroy_game(game);
    missing := load_gltf(game, "missing.gltf");

    assert(!missing.ok && missing.error.count > 0);
    bad := load_gltf(game, "bad.gltf");

    assert(!bad.ok && bad.error.count > 0);
    assert(!is_valid(instantiate_model(game, bad)));
    assert(!is_valid(load_texture(*game.assets, "bad.gltf")));
    assert(game.assets.meshes.live == 0);
} @test

assets_wav_round_trips :: (t: *Test) {
    clip := Audio_Clip.{ channels = 2, sample_rate = 22050 };
    for 0..99 array_add(*clip.samples, sin(cast(float) it * 0.1) * 0.5, cos(cast(float) it * 0.1) * 0.25);

    defer release_asset(*clip);

    pcm := encode_wav(clip);

    defer Basic.free(pcm.data);
    back, ok := decode_wav(pcm);

    defer release_asset(*back);
    assert(ok && back.channels == 2 && back.sample_rate == 22050 && back.samples.count == 200);
    for clip.samples assert(abs(it - back.samples[it_index]) < 1.0 / 16000);

    exact := encode_wav(clip, float_format = true);

    defer Basic.free(exact.data);
    back2, ok2 := decode_wav(exact);

    defer release_asset(*back2);
    assert(ok2 && back2.samples.count == 200);
    for clip.samples assert(it == back2.samples[it_index]);

    _, ok3 := decode_wav("RIFF....WAVEjunk");

    assert(!ok3);
    _, ok4 := decode_wav("");

    assert(!ok4);
} @test

assets_sound_loads_and_hot_reloads :: (t: *Test) {
    folder := assets_test_folder("sound");

    defer Assets_Fs.remove_tree(folder);
    file := tprint("%/beep.wav", folder);

    clip := Audio_Clip.{ channels = 1, sample_rate = 8000 };

    for 0..7999 array_add(*clip.samples, 0.5);

    bytes := encode_wav(clip);

    assert(Assets_Files.write_entire_file(file, bytes));
    Basic.free(bytes.data);
    Assets_Fs.set_modified(file, 1_000_000_000 * 1_000_000_000);

    game := create_game(.{ window = false, threads = 0, asset_root = folder });

    defer destroy_game(game);
    handle := load_sound(*game.assets, "beep.wav");

    assert(is_valid(handle));
    loaded := get(*game.assets.clips, handle);

    assert(loaded.sample_rate == 8000 && approx_equal(duration(loaded), 1.0, 0.0001) && approx_equal(loaded.samples[10], 0.5, 0.001));

    array_resize(*clip.samples, 4000);
    bytes = encode_wav(clip);
    assert(Assets_Files.write_entire_file(file, bytes));
    Basic.free(bytes.data);
    Assets_Fs.set_modified(file, 1_000_000_001 * 1_000_000_000);
    release_asset(*clip);

    assert(poll_hot_reload(game) == 1);
    assert(approx_equal(duration(get(*game.assets.clips, handle)), 0.5, 0.0001));
    assert(!is_valid(load_sound(*game.assets, "nothing.wav")));
} @test

#if OS != .WASM assets_ogg_decodes :: (t: *Test) {
    // The Vorbis decoder is a native library; the fixture lives in the standard library's tests.
    path := tprint("%../../../stdlib/Sound_Player/tests/fixtures/tone.ogg", #filepath);
    bytes, ok := Assets_Files.read_entire_file(path);

    assert(ok, "the Vorbis fixture is missing: %", path);
    defer Basic.free(bytes.data);

    clip, decoded := decode_sound(bytes, "tone.ogg");

    defer release_asset(*clip);
    assert(decoded && clip.channels >= 1 && clip.sample_rate > 0 && clip.samples.count > 0);
    peak := 0.0;
    for clip.samples peak = max(peak, abs(it));

    assert(peak > 0.05 && peak <= 1.0);

    _, bad := decode_sound("OggS not really", "x.ogg");

    assert(!bad);
} @test

// The CC0 models from tools/fetch_samples.py, when they have been downloaded (the test does nothing
// otherwise).
assets_downloaded_samples_load :: (t: *Test) {
    root := tprint("%../assets/downloaded", #filepath);
    if !Assets_Fs.is_directory(tprint("%/Suzanne", root)) return;

    game := create_game(.{ window = false, threads = 0, asset_root = root });

    defer destroy_game(game);

    suzanne := load_gltf(game, "Suzanne/Suzanne.gltf");

    defer free_model(*suzanne);
    assert(suzanne.ok && suzanne.primitives.count == 1);
    mesh := get(*game.assets.meshes, suzanne.primitives[0].mesh);

    assert(mesh.vertices.count > 1000 && mesh.indices.count % 3 == 0 && mesh.radius > 0);
    material := get(*game.assets.materials, suzanne.primitives[0].material);

    assert(is_valid(material.base_color_texture) && is_valid(material.metallic_roughness_texture));
    assert(get(*game.assets.textures, material.base_color_texture).format == .RGBA8_SRGB);
    assert(get(*game.assets.textures, material.metallic_roughness_texture).format == .RGBA8);
    assert(is_valid(instantiate_model(game, suzanne)));

    skin := load_gltf(game, "SimpleSkin/SimpleSkin.gltf");

    defer free_model(*skin);
    assert(skin.ok);
    skinned := get(*game.assets.meshes, skin.primitives[0].mesh);

    assert(skinned.skin.count == skinned.vertices.count && skinned.skin.count > 0);
    assert(approx_equal(skinned.skin[0].weights.x + skinned.skin[0].weights.y + skinned.skin[0].weights.z + skinned.skin[0].weights.w, 1, 0.0001));

    quad := load_gltf(game, "SimpleTexture/SimpleTexture.gltf");

    defer free_model(*quad);
    assert(quad.ok && quad.textures.count == 1);
} @test

// Removing assets of every kind, then freeing the pools, releases each item exactly once.
assets_remove_then_free_releases_once :: (t: *Test) {
    assets: Assets;
    mesh := add_mesh(*assets, make_box());
    texture := add_texture(*assets, make_checker(16, 4));
    material := add_material(*assets, .{ base_color_texture = texture });
    kept := add_mesh(*assets, make_sphere(0.5, 8, 4));

    remove_asset(*assets.meshes, mesh);
    remove_asset(*assets.textures, texture);
    remove_asset(*assets.materials, material);

    expect(get(*assets.meshes, mesh) == null);
    expect(get(*assets.materials, material) == null);
    expect(assets.meshes.live == 1 && assets.textures.live == 0 && assets.materials.live == 0);
    expect(is_free(*assets.meshes, mesh.index) && !is_free(*assets.meshes, kept.index));

    // A removed slot is reused, under a new generation.
    again := add_mesh(*assets, make_box());

    expect(again.index == mesh.index && again.generation != mesh.generation);

    free(*assets);
} @test
