// Run by tools/bindings/recipe_tests.py for each tested version of the `assimp` recipe.

#import "Basic";
#import "Extensions/Bindings/Assimp";
#import "String";

// One quad with a named material.
MODEL :: #string END
v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
usemtl paint
f 1 2 3 4
END

main :: () {
    print("version %.%.%\n", aiGetVersionMajor(), aiGetVersionMinor(), aiGetVersionPatch());

    flags := aiPostProcessSteps.aiProcess_Triangulate | .aiProcess_JoinIdenticalVertices;
    scene := aiImportFileFromMemory(MODEL.data, cast(u32) MODEL.count, cast(u32) flags, "obj");

    assert(scene != null, "%", to_string(aiGetErrorString()));
    defer aiReleaseImport(scene);

    assert(scene.mNumMeshes == 1);
    mesh := scene.mMeshes[0];

    assert(mesh.mNumVertices == 4);
    // The quad is cut into two triangles.
    assert(mesh.mNumFaces == 2);

    for 0..mesh.mNumFaces - 1 assert(mesh.mFaces[it].mNumIndices == 3);

    corner := mesh.mVertices[mesh.mFaces[0].mIndices[0]];

    assert(corner.x == 0 || corner.x == 1);

    // A material's name, by the key `AI_MATKEY_NAME` stands for.
    name: aiString;
    found := aiGetMaterialString(scene.mMaterials[mesh.mMaterialIndex], "?mat.name", 0, 0, *name);

    assert(found == .aiReturn_SUCCESS);
    assert(string.{ name.length, name.data.data } == "paint");

    // The scene written as glTF in memory.
    blob := aiExportSceneToBlob(scene, "gltf2", 0);

    assert(blob != null && blob.size > 0);
    defer aiReleaseExportBlob(blob);

    print("ok\n");
}
