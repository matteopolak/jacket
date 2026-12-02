// Properties on random scenes: every grid and tree query must return exactly what a scan over all
// items returns, before and after items move or are deleted.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";
#import "Extensions/Geometry";
#import "Extensions/Spatial";
#import "Math";

// ---- Scenes ----

Scene :: struct {
    count: int;
    items: [80] Bvh_Item(3, float32, int);
    // A second set of boxes the items move to.
    moved: [80] Aabb3;
    probe: Aabb3;
    center: Vec3;
    radius: float32;
    ray: Ray3;
}

uniform :: (rng: *Rng, low: float64, high: float64) -> float32 {
    return cast(float32) (low + (high - low) * rng_unit(rng));
}

any_point :: (rng: *Rng, extent: float64) -> Vec3 {
    return .{ uniform(rng, -extent, extent), uniform(rng, -extent, extent), uniform(rng, -extent, extent) };
}

any_box :: (rng: *Rng) -> Aabb3 {
    c := any_point(rng, 20);
    h := Vec3.{ uniform(rng, 0.05, 3), uniform(rng, 0.05, 3), uniform(rng, 0.05, 3) };
    return .{ c - h, c + h };
}

any_scene :: (rng: *Rng) -> Scene {
    scene: Scene;
    scene.count = cast(int) rng_below(rng, 81);

    for i: 0..scene.count - 1 {
        scene.items[i] = .{ i * 3 + 1, any_box(rng) };
        scene.moved[i] = any_box(rng);
    }

    scene.probe = any_box(rng);
    scene.probe.max += Vec3.{ 4, 4, 4 };
    scene.center = any_point(rng, 20);
    scene.radius = uniform(rng, 0.1, 12);
    scene.ray = .{ any_point(rng, 25), normalize_or(any_point(rng, 1), Vec3.Y) };

    return scene;
}

any_scene_2d :: (rng: *Rng) -> Scene2 {
    scene: Scene2;
    scene.count = cast(int) rng_below(rng, 81);

    for i: 0..scene.count - 1 {
        c := Vec2.{ uniform(rng, -20, 20), uniform(rng, -20, 20) };
        h := Vec2.{ uniform(rng, 0.05, 3), uniform(rng, 0.05, 3) };
        scene.items[i] = .{ i, .{ c - h, c + h } };
    }

    c := Vec2.{ uniform(rng, -20, 20), uniform(rng, -20, 20) };

    scene.center = c;
    scene.radius = uniform(rng, 0.1, 12);
    scene.probe = .{ c - Vec2.{ 5, 3 }, c + Vec2.{ 4, 6 } };

    return scene;
}

Scene2 :: struct {
    count: int;
    items: [80] Bvh_Item(2, float32, int);
    probe: Aabb2;
    center: Vec2;
    radius: float32;
}

// ---- Scans to compare with ----

sorted :: (found: [] int) -> [..] int {
    copy: [..] int;
    for found array_add(*copy, it);

    for i: 1..copy.count - 1 {
        j := i;

        while j > 0 && copy[j - 1] > copy[j] {
            t := copy[j];
            copy[j] = copy[j - 1];
            copy[j - 1] = t;
            j -= 1;
        }
    }

    return copy;
}

same_handles :: (found: [] int, wanted: [] int) -> bool {
    a := sorted(found);
    b := sorted(wanted);

    defer array_free(a);
    defer array_free(b);
    if a.count != b.count return false;

    for a if it != b[it_index] return false;

    return true;
}

scan :: (scene: *Scene, shape: $S) -> [..] int {
    result: [..] int;

    for i: 0..scene.count - 1 {
        if overlaps(shape, scene.items[i].box) array_add(*result, scene.items[i].handle);
    }

    return result;
}

fill_grid :: (grid: *Grid(3, float32, int), scene: *Scene) {
    for i: 0..scene.count - 1 insert(grid, scene.items[i].handle, scene.items[i].box);
}

// ---- Grid ----

a_grid_box_query_matches_a_scan :: (scene: Scene) {
    grid: Grid(3, float32, int);

    init(*grid, 5);
    defer deinit(*grid);
    fill_grid(*grid, *scene);

    found: [..] int;

    defer array_free(found);
    query(*grid, scene.probe, *found);

    wanted := scan(*scene, scene.probe);

    defer array_free(wanted);
    expect(same_handles(found, wanted), tprint("found % wanted %", found.count, wanted.count));
} @test @property(200) @generate(any_scene)

a_grid_radius_query_matches_a_scan :: (scene: Scene) {
    grid: Grid(3, float32, int);

    init(*grid, 3);
    defer deinit(*grid);
    fill_grid(*grid, *scene);

    found: [..] int;

    defer array_free(found);
    query_radius(*grid, scene.center, scene.radius, *found);

    wanted := scan(*scene, Sphere3.{ scene.center, scene.radius });

    defer array_free(wanted);
    expect(same_handles(found, wanted), tprint("found % wanted %", found.count, wanted.count));
} @test @property(200) @generate(any_scene)

a_grid_with_one_big_cell_still_matches_a_scan :: (scene: Scene) {
    // Every item shares a few cells, and hashed cells collide: the answer must not change.
    grid: Grid(3, float32, int);

    init(*grid, 200);
    defer deinit(*grid);
    fill_grid(*grid, *scene);

    found: [..] int;

    defer array_free(found);
    query(*grid, scene.probe, *found);

    wanted := scan(*scene, scene.probe);

    defer array_free(wanted);
    expect(same_handles(found, wanted), "one big cell");
} @test @property(100) @generate(any_scene)

a_grid_with_tiny_cells_matches_a_scan :: (scene: Scene) {
    grid: Grid(3, float32, int);

    init(*grid, 0.5);
    defer deinit(*grid);
    fill_grid(*grid, *scene);

    found: [..] int;

    defer array_free(found);
    query_radius(*grid, scene.center, scene.radius, *found);

    wanted := scan(*scene, Sphere3.{ scene.center, scene.radius });

    defer array_free(wanted);
    expect(same_handles(found, wanted), "tiny cells");
} @test @property(60) @generate(any_scene)

a_grid_follows_moves_and_deletes :: (scene: Scene) {
    grid: Grid(3, float32, int);

    init(*grid, 4);
    defer deinit(*grid);
    fill_grid(*grid, *scene);

    live := scene;

    for i: 0..scene.count - 1 {
        if i % 3 == 0 {
            expect(move(*grid, scene.items[i].handle, scene.moved[i]), "move");
            live.items[i].box = scene.moved[i];
        } else if i % 3 == 1 {
            expect(delete(*grid, scene.items[i].handle), "delete");
        }
    }

    // The scan sees only items that were moved or never touched.
    kept := Scene.{};

    for i: 0..scene.count - 1 {
        if i % 3 == 1 continue;
        kept.items[kept.count] = live.items[i];
        kept.count += 1;
    }

    expect(grid.count == kept.count, tprint("count % vs %", grid.count, kept.count));

    found: [..] int;

    defer array_free(found);
    query(*grid, scene.probe, *found);

    wanted := scan(*kept, scene.probe);

    defer array_free(wanted);
    expect(same_handles(found, wanted), tprint("found % wanted %", found.count, wanted.count));
} @test @property(150) @generate(any_scene)

a_two_dimensional_grid_matches_a_scan :: (scene: Scene2) {
    grid: Grid(2, float32, int);

    init(*grid, 4);
    defer deinit(*grid);

    for i: 0..scene.count - 1 insert(*grid, scene.items[i].handle, scene.items[i].box);

    found: [..] int;

    defer array_free(found);
    query(*grid, scene.probe, *found);

    radius_found: [..] int;

    defer array_free(radius_found);
    query_radius(*grid, scene.center, scene.radius, *radius_found);

    wanted: [..] int;
    radius_wanted: [..] int;

    defer array_free(wanted);
    defer array_free(radius_wanted);

    for i: 0..scene.count - 1 {
        if overlaps(scene.probe, scene.items[i].box) array_add(*wanted, scene.items[i].handle);
        if overlaps(Sphere2.{ scene.center, scene.radius }, scene.items[i].box) array_add(*radius_wanted, scene.items[i].handle);
    }

    expect(same_handles(found, wanted), "box");
    expect(same_handles(radius_found, radius_wanted), "radius");
} @test @property(200) @generate(any_scene_2d)

// ---- Bvh ----

a_tree_box_query_matches_a_scan :: (scene: Scene, leaf: int) {
    bvh: Bvh(3, float32, int);
    items := array_view(scene.items, 0, scene.count);

    build(*bvh, items, .{ leaf_size = 1 + leaf % 6, bins = ifx leaf % 2 == 0 then 16 else 0 });
    defer deinit(*bvh);

    found: [..] int;

    defer array_free(found);
    query(*bvh, scene.probe, *found);

    wanted := scan(*scene, scene.probe);

    defer array_free(wanted);
    expect(same_handles(found, wanted), tprint("found % wanted %", found.count, wanted.count));

    radius_found: [..] int;

    defer array_free(radius_found);
    query_radius(*bvh, scene.center, scene.radius, *radius_found);

    radius_wanted := scan(*scene, Sphere3.{ scene.center, scene.radius });

    defer array_free(radius_wanted);
    expect(same_handles(radius_found, radius_wanted), "radius");
} @test @property(300) @generate(any_scene) @generate(any_leaf)

any_leaf :: (rng: *Rng) -> int {
    return cast(int) rng_below(rng, 12);
}

a_tree_follows_moves_after_refit_and_rebuild :: (scene: Scene) {
    bvh: Bvh(3, float32, int);
    items := array_view(scene.items, 0, scene.count);

    build(*bvh, items, .{ leaf_size = 2 });
    defer deinit(*bvh);

    live := scene;

    for i: 0..scene.count - 1 {
        if i % 2 == 0 {
            expect(move(*bvh, scene.items[i].handle, scene.moved[i]), "move");
            live.items[i].box = scene.moved[i];
        }
    }

    wanted := scan(*live, scene.probe);

    defer array_free(wanted);

    refit(*bvh);
    found: [..] int;

    defer array_free(found);
    query(*bvh, scene.probe, *found);
    expect(same_handles(found, wanted), "after refit");

    rebuild(*bvh);
    found.count = 0;
    query(*bvh, scene.probe, *found);
    expect(same_handles(found, wanted), "after rebuild");
} @test @property(150) @generate(any_scene)

a_two_dimensional_tree_matches_a_scan :: (scene: Scene2) {
    bvh: Bvh(2, float32, int);

    build(*bvh, array_view(scene.items, 0, scene.count), .{ leaf_size = 3 });
    defer deinit(*bvh);

    found: [..] int;

    defer array_free(found);
    query(*bvh, scene.probe, *found);

    wanted: [..] int;

    defer array_free(wanted);

    for i: 0..scene.count - 1 {
        if overlaps(scene.probe, scene.items[i].box) array_add(*wanted, scene.items[i].handle);
    }

    expect(same_handles(found, wanted), "box");
} @test @property(200) @generate(any_scene_2d)

// ---- Rays ----

// The nearest box along the ray by a scan.
nearest_box :: (scene: *Scene, ray: Ray3) -> int, float32, bool {
    best := -1;
    best_distance: float32 = 0;

    for i: 0..scene.count - 1 {
        hit, ok := raycast(ray, scene.items[i].box);
        if ok && (best < 0 || hit.distance < best_distance) {
            best = scene.items[i].handle;
            best_distance = hit.distance;
        }
    }

    return best, best_distance, best >= 0;
}

a_tree_ray_cast_finds_the_nearest_box :: (scene: Scene) {
    bvh: Bvh(3, float32, int);

    build(*bvh, array_view(scene.items, 0, scene.count));
    defer deinit(*bvh);

    handle, distance, found := raycast_boxes(*bvh, scene.ray);
    wanted, wanted_distance, wanted_found := nearest_box(*scene, scene.ray);

    expect(found == wanted_found, tprint("found % wanted %", found, wanted_found));
    if found expect(abs(distance - wanted_distance) < 1.0e-4, tprint("distance % vs % (handles % %)", distance, wanted_distance, handle, wanted));
} @test @property(300) @generate(any_scene)

// The exact shape of an item is a sphere inside its box.
inner_sphere :: (box: Aabb3) -> Sphere3 {
    return .{ center(box), min(half_extents(box).x, min(half_extents(box).y, half_extents(box).z)) };
}

exact_sphere :: (handle: int, ray: Ray3, limit: float32, data: *void) -> float32, bool {
    scene := cast(*Scene) data;
    box := scene.items[(handle - 1) / 3].box;
    hit, ok := raycast(ray, inner_sphere(box), limit);
    return hit.distance, ok;
}

a_tree_ray_cast_with_an_exact_test_finds_the_nearest_shape :: (scene: Scene) {
    bvh: Bvh(3, float32, int);

    build(*bvh, array_view(scene.items, 0, scene.count), .{ leaf_size = 2 });
    defer deinit(*bvh);

    live := scene;
    _, distance, found := raycast(*bvh, scene.ray, exact_sphere, *live);

    best_distance: float32 = 0;
    wanted_found := false;

    for i: 0..scene.count - 1 {
        hit, ok := raycast(scene.ray, inner_sphere(scene.items[i].box));
        if ok && (!wanted_found || hit.distance < best_distance) {
            best_distance = hit.distance;
            wanted_found = true;
        }
    }

    expect(found == wanted_found, tprint("found % wanted %", found, wanted_found));
    if found expect(abs(distance - best_distance) < 1.0e-4, tprint("distance % vs %", distance, best_distance));
} @test @property(300) @generate(any_scene)

a_ray_cast_limit_hides_farther_boxes :: (scene: Scene) {
    bvh: Bvh(3, float32, int);

    build(*bvh, array_view(scene.items, 0, scene.count));
    defer deinit(*bvh);

    _, distance, found := raycast_boxes(*bvh, scene.ray);
    if !found return;

    _, _, nearer := raycast_boxes(*bvh, scene.ray, distance * 0.5 - 0.001);

    expect(!nearer || distance == 0, "a hit closer than the nearest one");

    _, again, found_again := raycast_boxes(*bvh, scene.ray, distance + 0.01);

    expect(found_again && abs(again - distance) < 1.0e-5, "limit just past the hit");
} @test @property(200) @generate(any_scene)

// ---- Frustum ----

a_tree_frustum_query_matches_a_scan :: (scene: Scene) {
    bvh: Bvh(3, float32, int);

    build(*bvh, array_view(scene.items, 0, scene.count), .{ leaf_size = 2 });
    defer deinit(*bvh);

    view := look_at_rh(Mat4, scene.ray.origin, scene.ray.origin + scene.ray.direction, Vec3.Y);
    frustum := frustum_zo(Frustum, perspective_rh_zo(Mat4, PI / 2.5, 1.3, 0.5, 30) * view);

    found: [..] int;

    defer array_free(found);
    query_frustum(*bvh, frustum, *found);

    wanted: [..] int;

    defer array_free(wanted);

    for i: 0..scene.count - 1 {
        if classify(frustum, scene.items[i].box) != .OUTSIDE array_add(*wanted, scene.items[i].handle);
    }

    expect(same_handles(found, wanted), tprint("found % wanted %", found.count, wanted.count));
} @test @property(200) @generate(any_scene)
