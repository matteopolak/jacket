#import "Basic";
#import "Extensions/Linear";
#import,dir "../modules/Navigation";

// Shared by the navigation_* tests: a little level made of triangles, and helpers to measure paths.

// The level: triangles with their areas, plus boxes and off-mesh links.
Nav_Test_Scene :: struct {
    vertices: [..] Vec3;
    indices: [..] s32;
    areas: [..] u8;
    boxes: [..] Nav_Box;
    links: [..] Nav_Off_Mesh_Link;
}

// Frees a scene's arrays.
nav_test_free :: (scene: *Nav_Test_Scene) {
    array_free(scene.vertices);
    array_free(scene.indices);
    array_free(scene.areas);
    array_free(scene.boxes);
    array_free(scene.links);
}

// The scene as bake input.
nav_test_input :: (scene: *Nav_Test_Scene) -> Nav_Input {
    return .{ vertices = scene.vertices, indices = scene.indices, areas = scene.areas, boxes = scene.boxes,
              off_mesh_links = scene.links };
}

// Adds a flat or sloped four-cornered surface, whatever its winding, facing `outward`.
nav_test_quad :: (scene: *Nav_Test_Scene, a: Vec3, b: Vec3, c: Vec3, d: Vec3, outward: Vec3, area: u8) {
    first := cast(s32) scene.vertices.count;

    if dot(cross(b - a, c - a), outward) >= 0 {
        array_add(*scene.vertices, a);
        array_add(*scene.vertices, b);
        array_add(*scene.vertices, c);
        array_add(*scene.vertices, d);
    } else {
        array_add(*scene.vertices, a);
        array_add(*scene.vertices, d);
        array_add(*scene.vertices, c);
        array_add(*scene.vertices, b);
    }

    for i: s32.[0, 1, 2, 0, 2, 3] array_add(*scene.indices, first + i);

    array_add(*scene.areas, area);
    array_add(*scene.areas, area);
}

// A horizontal floor over [x0, x1] x [z0, z1] at height y.
nav_test_floor :: (scene: *Nav_Test_Scene, x0: float, z0: float, x1: float, z1: float, y: float, area: u8 = NAV_AREA_GROUND) {
    nav_test_quad(scene, .{ x0, y, z0 }, .{ x1, y, z0 }, .{ x1, y, z1 }, .{ x0, y, z1 }, .{ 0, 1, 0 }, area);
}

// A slope from height `y0` at x0 to `y1` at x1, over [z0, z1].
nav_test_ramp :: (scene: *Nav_Test_Scene, x0: float, x1: float, z0: float, z1: float, y0: float, y1: float) {
    nav_test_quad(scene, .{ x0, y0, z0 }, .{ x1, y1, z0 }, .{ x1, y1, z1 }, .{ x0, y0, z1 }, .{ 0, 1, 0 }, NAV_AREA_GROUND);
}

// A solid box. Its top is walkable ground unless `area` is NAV_AREA_NONE (a wall).
nav_test_box :: (scene: *Nav_Test_Scene, lo: Vec3, hi: Vec3, area: u8 = NAV_AREA_NONE) {
    nav_test_quad(scene, .{ lo.x, hi.y, lo.z }, .{ hi.x, hi.y, lo.z }, .{ hi.x, hi.y, hi.z }, .{ lo.x, hi.y, hi.z }, .{ 0, 1, 0 }, area);
    nav_test_quad(scene, .{ lo.x, lo.y, lo.z }, .{ hi.x, lo.y, lo.z }, .{ hi.x, lo.y, hi.z }, .{ lo.x, lo.y, hi.z }, .{ 0, -1, 0 }, NAV_AREA_NONE);
    nav_test_quad(scene, .{ lo.x, lo.y, lo.z }, .{ hi.x, lo.y, lo.z }, .{ hi.x, hi.y, lo.z }, .{ lo.x, hi.y, lo.z }, .{ 0, 0, -1 }, NAV_AREA_NONE);
    nav_test_quad(scene, .{ lo.x, lo.y, hi.z }, .{ hi.x, lo.y, hi.z }, .{ hi.x, hi.y, hi.z }, .{ lo.x, hi.y, hi.z }, .{ 0, 0, 1 }, NAV_AREA_NONE);
    nav_test_quad(scene, .{ lo.x, lo.y, lo.z }, .{ lo.x, lo.y, hi.z }, .{ lo.x, hi.y, hi.z }, .{ lo.x, hi.y, lo.z }, .{ -1, 0, 0 }, NAV_AREA_NONE);
    nav_test_quad(scene, .{ hi.x, lo.y, lo.z }, .{ hi.x, lo.y, hi.z }, .{ hi.x, hi.y, hi.z }, .{ hi.x, hi.y, lo.z }, .{ 1, 0, 0 }, NAV_AREA_NONE);
}

// The length of a path through points.
nav_test_length :: (points: [] Vec3) -> float {
    total: float = 0;
    for i: 1..points.count - 1 total += distance(points[i - 1], points[i]);
    return total;
}

// Distance on the ground plane.
nav_test_flat :: (a: Vec3, b: Vec3) -> float {
    return sqrt((a.x - b.x) * (a.x - b.x) + (a.z - b.z) * (a.z - b.z));
}

// A path between two points on a mesh, with a status.
nav_test_path :: (mesh: *Nav_Mesh, from: Vec3, to: Vec3, out: *[..] Vec3, filter := Nav_Filter.{}) -> Nav_Path_Status {
    query := create_query(mesh);
    defer close(query);
    return find_path_points(query, from, to, filter, out);
}
