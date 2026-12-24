// Run by tools/bindings/recipe_tests.py for each tested version of the `meshoptimizer` recipe.

#import "Basic";
#import "Math";
#import "Extensions/Bindings/MeshOptimizer";

main :: () {
    print("version %.%\n", MESHOPTIMIZER_VERSION / 1000, MESHOPTIMIZER_VERSION / 10 % 100);

    // A square of two triangles, with the two corners they share written twice.
    corners := Vector3.[.{ 0, 0, 0 }, .{ 1, 0, 0 }, .{ 1, 1, 0 }, .{ 0, 0, 0 }, .{ 1, 1, 0 }, .{ 0, 1, 0 }];
    remap: [6] u32;
    indices: [6] u32;
    vertices: [6] Vector3;

    unique := meshopt_generateVertexRemap(remap.data, null, corners.count, corners.data, corners.count, size_of(Vector3));

    assert(unique == 4, "% vertices", unique);
    meshopt_remapIndexBuffer(indices.data, null, indices.count, remap.data);
    meshopt_remapVertexBuffer(vertices.data, corners.data, corners.count, size_of(Vector3), remap.data);
    for indices assert(it < 4 && vertices[it] == corners[it_index]);

    // Allocates, so it calls the library's own allocator.
    optimized: [6] u32;

    meshopt_optimizeVertexCache(optimized.data, indices.data, indices.count, unique);

    statistics := meshopt_analyzeVertexCache(optimized.data, optimized.count, unique, 16, 0, 0);

    assert(statistics.vertices_transformed == 4);

    print("ok\n");
}
