// Run by tools/bindings/recipe_tests.py for each tested version of the `ufbx` recipe.

#import "Basic";
#import "Extensions/Bindings/Ufbx";

main :: () {
    version := UFBX_VERSION;

    print("version %.%.%\n", version / 1000000, (version / 1000) % 1000, version % 1000);

    obj := "v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n";

    opts: ufbx_load_opts;
    opts.file_format = .UFBX_FILE_FORMAT_OBJ;

    error: ufbx_error;
    scene := ufbx_load_memory(obj.data, cast(u64) obj.count, *opts, *error);

    assert(scene != null);
    defer ufbx_free_scene(scene);

    assert(scene.meshes.count == 1);
    mesh := scene.meshes.data[0];

    assert(mesh.num_faces == 1 && mesh.num_triangles == 1 && mesh.num_vertices == 3);

    print("ok\n");
}
