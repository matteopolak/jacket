// Builds hills from noise: a grid mesh whose heights come from fractal value noise, a collider
// that matches it, and trees scattered where a second noise says the ground is good for them. The
// same seed gives the same land every time; change `seed` or `height` and the land is rebuilt. It
// runs in the scene view too (@Edit_Mode). The trees are `Editor_Only`, so they are made fresh
// and never saved into the scene.
Terrain :: struct @Script @Edit_Mode {
    size: float = 80; @range(10,300) // metres across
    cells: s32 = 64; @range(8,200) // grid squares per side
    height: float = 7; @range(0,30)
    seed: u32 = 11;
    trees: s32 = 60; @range(0,400)
    grass: Color = .{ 0.2, 0.42, 0.16, 1 };
    built_with: Vec3; @transient // size, height and seed of the land that stands
    trees_made: [..] Entity; @transient
}

update :: (terrain: *Terrain, entity: Entity, game: *Game, dt: float) {
    want := Vec3.{ terrain.size, terrain.height, cast(float) terrain.seed + cast(float) terrain.cells * 1000 + cast(float) terrain.trees * 0.5 };
    if terrain.built_with == want return;

    for terrain.trees_made if alive(*game.world, it) despawn(*game.world, it);

    terrain.trees_made.count = 0;
    terrain.built_with = want;

    mesh, heights := make_terrain(terrain.size, terrain.cells, terrain.height, terrain.seed);
    name := tprint("terrain % % % %", terrain.size, terrain.cells, terrain.height, terrain.seed);

    handle := find(*game.assets.meshes, name);

    if is_valid(handle) release_asset(*mesh);
    else handle = add_mesh(*game.assets, mesh, name);

    material := plain_material(game, terrain.grass, 0.95);

    set_mesh(game, entity, handle, material);

    if !has(*game.world, entity, Collider) {
        add(*game.world, entity, Rigid_Body.{ kind = .STATIC });
        add(*game.world, entity, Collider.{ shape = .TRIANGLE_MESH, mesh = handle });
    }

    scatter_trees(terrain, game, heights);
    free(heights.data);
}

#scope_file

Terrain_Noise :: #import "Extensions/Noise";

set_mesh :: (game: *Game, entity: Entity, mesh: Mesh_Handle, material: Material_Handle) {
    renderer := get(*game.world, entity, Mesh_Renderer);

    if renderer {
        renderer.mesh = mesh;
        renderer.material = material;
    } else {
        add(*game.world, entity, Mesh_Renderer.{ mesh = mesh, material = material });
    }
}

// A tree stands on a spot when a noise field (a different seed from the hills) is high there, so
// they gather in groves. `heights` is the terrain's own grid, so the trunk meets the ground.
scatter_trees :: (terrain: *Terrain, game: *Game, heights: [] float) {
    noise := Terrain_Noise.make_noise(terrain.seed + 1000);
    n := terrain.cells + 1;
    placed := 0;
    attempt: u32;

    while placed < terrain.trees && attempt < cast(u32) terrain.trees * 20 {
        // Random spots from a hash, so no state is kept between runs.
        fx := Terrain_Noise.unit_float(Terrain_Noise.hash(attempt * 2, terrain.seed));
        fz := Terrain_Noise.unit_float(Terrain_Noise.hash(attempt * 2 + 1, terrain.seed));

        attempt += 1;

        grove := Terrain_Noise.fbm(*noise, Vec2.{ fx, fz } * 3, .{ octaves = 2 }, .SIMPLEX);
        if grove < 0.0 continue;

        h := heights[cast(s64) (fz * cast(float) (n - 1) + 0.5) * n + cast(s64) (fx * cast(float) (n - 1) + 0.5)];
        if h < terrain.height * 0.2 continue; // not in the valleys: that is where the water goes

        base := Vec3.{ (fx - 0.5) * terrain.size, h, (fz - 0.5) * terrain.size };
        scale := 0.8 + 0.6 * Terrain_Noise.unit_float(Terrain_Noise.hash(attempt, 77));

        trunk := spawn_shape(game, .CYLINDER, base + Vec3.{ 0, 0.8 * scale, 0 }, .{ 0.32, 0.2, 0.1, 1 }, 0.9, 0.0, Vec3.{ 0.3, 1.6, 0.3 } * scale);
        crown := spawn_shape(game, .SPHERE, base + Vec3.{ 0, 2.2 * scale, 0 }, .{ 0.1, 0.35 + grove * 0.2, 0.1, 1 }, 0.8, 0.0, Vec3.{ 1.8, 2.2, 1.8 } * scale);

        add(*game.world, trunk, Editor_Only.{});
        add(*game.world, crown, Editor_Only.{});
        array_add(*terrain.trees_made, trunk);
        array_add(*terrain.trees_made, crown);
        placed += 1;
    }
}
