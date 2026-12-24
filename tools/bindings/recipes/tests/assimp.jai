// Run by tools/bindings/recipe_tests.py for each tested version of the `assimp` recipe.

#import "Basic";
#import "Extensions/Bindings/Assimp";

// Two triangles, a square of side 1.
OBJ :: #string DONE
v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
f 1 2 3 4
DONE

// One triangle, under a node moved to x = 5. Its buffer is three positions and three 16-bit indices.
GLTF :: #string DONE
{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
 "nodes":[{"name":"moved","mesh":0,"translation":[5,0,0]}],
 "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
 "buffers":[{"byteLength":42,"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAABAAIA"}],
 "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":6}],
 "accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
              {"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}]}
DONE

load :: (text: string, hint: *u8) -> *aiScene {
    flags := cast(u32) aiPostProcessSteps.Triangulate | cast(u32) aiPostProcessSteps.JoinIdenticalVertices;
    scene := aiImportFileFromMemory(text.data, cast(u32) text.count, flags, hint);
    assert(scene != null, "%", to_string(aiGetErrorString()));
    return scene;
}

// The triangles below `node`, and the largest x of their corners, with each node's translation applied.
walk :: (scene: *aiScene, node: *aiNode, offset: float, triangles: *int, largest: *float) {
    x := offset + node.mTransformation.a4;
    for 0..cast(int) node.mNumMeshes - 1 {
        mesh := scene.mMeshes[node.mMeshes[it]];
        for face_index: 0..cast(int) mesh.mNumFaces - 1 {
            face := mesh.mFaces[face_index];
            assert(face.mNumIndices == 3);
            for corner: 0..2 {
                index := face.mIndices[corner];
                assert(index < mesh.mNumVertices);
                if x + mesh.mVertices[index].x > largest.*  largest.* = x + mesh.mVertices[index].x;
            }
            triangles.* += 1;
        }
    }
    for 0..cast(int) node.mNumChildren - 1  walk(scene, node.mChildren[it], x, triangles, largest);
}

check :: (text: string, hint: *u8, expected_triangles: int, expected_x: float) {
    scene := load(text, hint);
    defer aiReleaseImport(scene);

    triangles := 0;
    largest := 0.0;
    walk(scene, scene.mRootNode, 0, *triangles, *largest);
    assert(triangles == expected_triangles, "% triangles", triangles);
    assert(largest == expected_x, "largest x %", largest);
}

main :: () {
    print("version %.%.%\n", aiGetVersionMajor(), aiGetVersionMinor(), aiGetVersionPatch());

    // Importers that upstream leaves off, and the recipe turns on.
    assert(aiIsExtensionSupported(".usda") != 0);
    assert(aiIsExtensionSupported(".m3d") != 0);

    check(OBJ, "obj", 2, 1);
    check(GLTF, "gltf2", 1, 6);

    print("ok\n");
}
