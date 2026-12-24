// The loader and the rasterizer, checked against what the built-in scene must contain.

#import "Basic";
#import "Extensions/Image";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../render";

demo_scene :: () -> Scene {
    glb := demo_model();

    defer free(glb);
    scene, problem := load_scene(glb);

    assert(problem == "", problem);

    return scene;
}

// One white triangle of side 2 facing +z, around the origin.
one_triangle :: () -> Scene {
    scene: Scene;
    triangle: Triangle;

    triangle.position = .[.{ -1, -1, 0 }, .{ 1, -1, 0 }, .{ 0, 1, 0 }];
    triangle.normal = .[.{ 0, 0, 1 }, .{ 0, 0, 1 }, .{ 0, 0, 1 }];
    array_add(*scene.triangles, triangle);
    array_add(*scene.materials, .{});

    return scene;
}

// The red channel, which the sky keeps low and a lit white surface high.
red_at :: (picture: Image, x: s64, y: s64) -> u8 {
    return picture.pixels[(y * picture.width + x) * 3];
}

the_built_in_model_has_every_part :: (t: *Test) {
    scene := demo_scene();

    defer free_scene(*scene);
    // The floor is 2 triangles, the ring 48 by 24 squares of 2, the box 6 faces of 2.
    expect_equal(scene.triangles.count, 2 + 48 * 24 * 2 + 12);
    expect_equal(scene.materials.count, 4); // three, and the one for primitives without
    expect_equal(scene.materials[0].texture.width, 64);
    // The floor reaches from -3 to 3.
    expect_equal(scene.low.x, -3);
    expect_equal(scene.high.z, 3);
} @test

a_surface_is_seen_from_the_front_only :: (t: *Test) {
    scene := one_triangle();

    defer free_scene(*scene);
    front := render(scene, .{ eye = .{ 0, 0, 4 }, target = .{ 0, 0, 0 } }, 64, 64);
    back := render(scene, .{ eye = .{ 0, 0, -4 }, target = .{ 0, 0, 0 } }, 64, 64);

    defer free(*front);
    defer free(*back);
    expect(red_at(front, 32, 36) > 150);
    expect(red_at(back, 32, 36) < 150);
} @test

the_nearer_surface_hides_the_farther_one :: (t: *Test) {
    scene := one_triangle();

    defer free_scene(*scene);
    // A red triangle behind the white one, added after it.
    behind := scene.triangles[0];

    for *behind.position it.z = -1;

    behind.material = 1;
    array_add(*scene.triangles, behind);
    array_add(*scene.materials, .{ color = .{ 1, 0, 0 } });

    picture := render(scene, .{ eye = .{ 0, 0, 4 }, target = .{ 0, 0, 0 } }, 64, 64);

    defer free(*picture);
    at := (36 * 64 + 32) * 3;

    expect(picture.pixels[at + 1] > 150, "the white triangle is in front");
} @test

a_triangle_through_the_camera_is_cut_at_the_near_plane :: (t: *Test) {
    scene := one_triangle();

    defer free_scene(*scene);
    // One corner far behind the eye.
    scene.triangles[0].position = .[.{ 1, -1, 0 }, .{ -1, -1, 0 }, .{ 0, -1, 10 }];
    scene.triangles[0].normal = .[.{ 0, 1, 0 }, .{ 0, 1, 0 }, .{ 0, 1, 0 }];
    picture := render(scene, .{ eye = .{ 0, 0, 4 }, target = .{ 0, -1, 0 } }, 64, 64);

    defer free(*picture);
    // The part in front of the eye fills the bottom of the picture.
    expect(red_at(picture, 32, 62) > 150);
} @test

threads_do_not_change_the_picture :: (t: *Test) {
    scene := demo_scene();

    defer free_scene(*scene);
    camera := frame_camera(scene, 0.5);
    alone := render(scene, camera, 160, 120);
    together := render(scene, camera, 160, 120, 4);

    defer free(*alone);
    defer free(*together);
    expect(cast(string) alone.pixels == cast(string) together.pixels);
} @test

a_broken_model_says_why :: (t: *Test) {
    _, problem := load_scene("glTF");

    expect(problem != "");
    _, problem = load_scene("{\"asset\":{\"version\":\"2.0\"}}");
    expect_equal(problem, "there are no triangles to draw");
} @test

a_tiny_model_is_not_cut_away :: (t: *Test) {
    scene := one_triangle();

    defer free_scene(*scene);

    for *scene.triangles[0].position it.* = it.* * 0.001;

    scene.low = .{ -0.001, -0.001, 0 };
    scene.high = .{ 0.001, 0.001, 0 };
    picture := render(scene, frame_camera(scene, 0), 64, 64);

    defer free(*picture);
    expect(red_at(picture, 32, 32) > 150);
} @test

a_corner_that_projects_far_off_the_picture_is_drawn :: (t: *Test) {
    scene := one_triangle();

    defer free_scene(*scene);
    // Just past the near plane and far to the side: millions of pictures away on screen.
    scene.triangles[0].position = .[.{ -1, -1, 0 }, .{ 10000000, -1, 3.9 }, .{ 0, 1, 0 }];
    picture := render(scene, .{ eye = .{ 0, 0, 4 }, target = .{ 0, 0, 0 }, near = 0.00001 }, 64, 64);

    defer free(*picture);
    expect(red_at(picture, 32, 36) > 150);
} @test

a_mirrored_node_is_not_drawn_inside_out :: (t: *Test) {
    scene, problem := load_scene("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"scale\":[-1,1,1]}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0}}]}],\"buffers\":[{\"byteLength\":36,\"uri\":\"data:application/octet-stream;base64,AACAvwAAgL8AAAAAAACAPwAAgL8AAAAAAAAAAAAAgD8AAAAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":36}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[-1,-1,0],\"max\":[1,1,0]}]}");

    require(problem == "", problem);
    defer free_scene(*scene);
    picture := render(scene, .{ eye = .{ 0, 0, 4 }, target = .{ 0, 0, 0 } }, 64, 64);

    defer free(*picture);
    expect(red_at(picture, 32, 36) > 150, "the face towards the camera is drawn");
} @test
