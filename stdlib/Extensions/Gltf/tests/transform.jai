#scope_file
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import "Extensions/Gltf";

TRANSFORMS :: "{\"asset\":{\"version\":\"2.0\"},\"scene\":0,\"scenes\":[{\"nodes\":[0,3]}],\"nodes\":[{\"translation\":[1,2,3],\"children\":[1]},{\"translation\":[1,0,0],\"rotation\":[0,0,0.70710678,0.70710678],\"scale\":[2,2,2],\"children\":[2]},{\"matrix\":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,5,1]},{}]}";

#scope_export
node_local_and_world_matrices :: () {
    asset, error := gltf_load(TRANSFORMS);

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);
    nodes := asset.document.nodes;

    // Scale applies first, then rotation, then translation.
    p := transform_point(gltf_node_local(nodes[1]), Vec3.X);

    expect(approx_equal(p, Vec3.{ 1, 2, 0 }, 0.0001));

    // A glTF matrix is column-major: its translation is the last column.
    m := gltf_node_local(nodes[2]);

    expect(m.cols[3] == Vec4.{ 0, 0, 5, 1 });
    expect(gltf_node_local(nodes[3]) == Mat4.IDENTITY);

    world, ok := gltf_node_world(*asset, 2);

    require(ok);
    expect(approx_equal(transform_point(world, Vec3.ZERO), Vec3.{ 2, 2, 13 }, 0.0001));

    root, root_ok := gltf_node_world(*asset, 3);

    expect(root_ok && root == Mat4.IDENTITY);

    _, out_of_range := gltf_node_world(*asset, 4);

    expect(!out_of_range);
} @test

// A hand-built asset has no parent index until validation builds it.
world_needs_checked_asset :: () {
    asset: Gltf_Asset;
    _, ok := gltf_node_world(*asset, 0);

    expect(!ok);
} @test

world_matrices_match_one_at_a_time :: () {
    asset, error := gltf_load(TRANSFORMS);

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);

    worlds, ok := gltf_world_matrices(*asset);

    require(ok);
    defer array_free(worlds);
    expect(worlds.count == asset.document.nodes.count);

    for worlds {
        one, one_ok := gltf_node_world(*asset, it_index);

        expect(one_ok && it == one);
    }
} @test

// Children listed before their parents still see the parent's transform.
world_matrices_with_a_child_before_its_parent :: () {
    asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"translation\":[0,0,1]},{\"translation\":[0,1,0],\"children\":[0]},{\"translation\":[1,0,0],\"children\":[1]}]}");

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);

    worlds, ok := gltf_world_matrices(*asset);

    require(ok);
    defer array_free(worlds);

    expect(approx_equal(transform_point(worlds[0], Vec3.ZERO), Vec3.ONE, 0.0001));
} @test

world_matrices_need_checked_asset :: () {
    asset: Gltf_Asset;

    asset.document.nodes = .[.{}];
    worlds, ok := gltf_world_matrices(*asset);

    expect(!ok && worlds.count == 0);
} @test

decomposing_a_node_matrix_gives_its_parts_back :: () {
    asset, error := gltf_load(TRANSFORMS);

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);

    translation, rotation, scale, ok := gltf_decompose(gltf_node_local(asset.document.nodes[1]));

    require(ok);
    expect(approx_equal(translation, Vec3.X, 0.0001));
    expect(approx_equal(scale, Vec3.{ 2, 2, 2 }, 0.0001));
    expect(approx_equal(rotation, rotation_z(Quat, radians(cast(float) 90.0)), 0.0001));
} @test

decomposing_a_mirrored_matrix_puts_the_flip_in_the_scale :: () {
    mirrored := gltf_node_local(.{ scale = .[-1, 2, 3], translation = .[4, 5, 6] });

    translation, rotation, scale, ok := gltf_decompose(mirrored);

    require(ok);
    expect(approx_equal(translation, Vec3.{ 4, 5, 6 }, 0.0001));
    expect(approx_equal(scale, Vec3.{ -1, 2, 3 }, 0.0001));

    back := from_scale_rotation_translation(Mat4, scale, rotation, translation);

    expect(approx_equal(back, mirrored, 0.0001));
} @test

decomposing_refuses_a_matrix_with_no_scale_or_a_projection :: () {
    flat := Mat4.IDENTITY;

    flat.cols[0].x = 0;
    _, _, _, ok := gltf_decompose(flat);

    expect(!ok);

    projective := Mat4.IDENTITY;

    projective.cols[0].w = 1;
    _, _, _, ok = gltf_decompose(projective);

    expect(!ok);
} @test

node_parts_are_linear_values :: () {
    asset, error := gltf_load(TRANSFORMS);

    require(error.kind == .NONE, error.message);
    defer gltf_free(*asset);
    nodes := asset.document.nodes;

    translation, rotation, scale, ok := gltf_node_trs(nodes[1]);

    require(ok);
    expect(translation == Vec3.X && scale == Vec3.{ 2, 2, 2 });
    expect(approx_equal(rotation, rotation_z(Quat, radians(cast(float) 90.0)), 0.0001));

    // Absent parts are identity.
    translation, rotation, scale, ok = gltf_node_trs(nodes[3]);

    require(ok);
    expect(translation == Vec3.ZERO && rotation == Quat.IDENTITY && scale == Vec3.ONE);

    // A node matrix is split into its parts.
    translation, _, _, ok = gltf_node_trs(nodes[2]);

    require(ok);
    expect(translation == Vec3.{ 0, 0, 5 });
} @test

// Shear has no translation, rotation and scale.
node_parts_of_a_sheared_matrix_fail :: () {
    node: Gltf_Node;
    node.matrix = .[1, 0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

    _, _, _, ok := gltf_node_trs(node);

    expect(!ok);
} @test
