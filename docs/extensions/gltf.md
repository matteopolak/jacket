# Gltf

`Extensions/Gltf` loads and writes glTF 2.0, as JSON or GLB, into typed structures. It treats the file as hostile: sizes are limited, everything is validated before it is read, and a problem comes back as an error that says where it is. It doesn't render, and doesn't decompress Draco or meshopt data.

```jai
#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Gltf";

TRIANGLE :: #string END
{
  "asset": { "version": "2.0" },
  "buffers": [{ "byteLength": 36, "uri": "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA" }],
  "bufferViews": [{ "buffer": 0, "byteLength": 36 }],
  "accessors": [{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0] }],
  "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }],
  "nodes": [{ "mesh": 0, "translation": [2, 0, 0] }],
  "scenes": [{ "nodes": [0] }]
}
END

main :: () {
    asset, error := gltf_load(TRIANGLE);
    defer gltf_error_free(*error);
    if error.kind != .NONE { print("%\n", error.kind); return; }
    defer gltf_free(*asset);

    positions, failure := gltf_unpack_vectors(*asset, 0, Vec3);
    defer gltf_error_free(*failure);
    print("%\n", positions);

    world, ok := gltf_node_world(*asset, 0);
    print("% %\n", ok, transform_point(world, positions[1]));
    array_free(positions);

    bytes, wrote := gltf_write(*asset, binary = true);
    defer gltf_error_free(*wrote);
    print("% bytes\n", bytes.count);
    free(bytes);

    _, problem := gltf_load("{\"asset\":{\"version\":\"1.0\"}}");
    print("% %\n", problem.kind, problem.path);
    gltf_error_free(*problem);
}
```

```text
[{0, 0, 0}, {1, 0, 0}, {0, 1, 0}]
true {3, 0, 0}
444 bytes
INVALID /asset/version
```

## Loading

`gltf_load` takes the file's contents as a `string` and returns a `Gltf_Asset` and a `Gltf_Error`, whose `kind` is `.NONE` on success. Release an asset with `gltf_free` and an error with `gltf_error_free`; `error_text(error)` gives one line to print. The glTF objects are in `asset.document`.

The loader reads no files unless you give it a `Gltf_Resolver` for external buffers and images. `gltf_local_resolve` is one that stays inside a folder:

```jai fragment
folder := "assets/robot";
resolver := Gltf_Resolver.{ gltf_local_resolve, *folder };
asset, error := gltf_load(text, resolver);
```

It rejects absolute paths, URL schemes, `..` and symbolic links that lead outside. It isn't available on wasm, where everything else works, so pass your own resolver there. A resolver of your own takes a URI and a byte limit, which it should enforce while reading, and returns bytes from `context.allocator`.

Loading validates the whole document: references, buffer ranges and accessor bounds, the node tree, attribute and index formats, skins, animations and cameras, and the headers of PNG and JPEG images. It doesn't decode pixels, so a damaged image with a good header still loads; call [`decode_image`](image.md) when you need them. A document is rejected for, among others:

- a value outside one of the specification's fixed sets, such as an unknown component type;
- an empty core array, a `null` property or an extension object that wasn't declared;
- node matrices that don't split into translation, rotation and scale;
- skin weights that are negative or don't sum to one, or a skinned node whose joints aren't in its scene;
- two animation channels aimed at one node and property.

Files that require `KHR_mesh_quantization` may store vertex data as bytes and shorts, and files using `KHR_texture_basisu` or `EXT_texture_webp` may use KTX2 and WebP images.

## Types

The structures and their names follow the specification, with its defaults. The fixed sets are enums (`Gltf_Component`, where `FLOAT` is 5126, `Gltf_Accessor_Type`, `Gltf_Mode` and so on). Optional indices are `Json_Field(u32)`, so a missing one differs from index zero. Unknown `extensions` and `extras` are kept as `Json_Value`s.

## Reading accessors

`gltf_unpack_vectors(*asset, i, Vec3)` reads a whole VEC2 to VEC4 accessor as [Linear](linear.md) vectors, `gltf_unpack_matrices(*asset, i, Mat4)` a matrix accessor, and `gltf_unpack_floats` any accessor as `count * components` floats. You free the returned data.

To read element by element without allocating, get a cursor with `gltf_accessor(*asset, index)`. `gltf_next_floats` returns 16 lanes, of which the first `cursor.components` are meaningful, and `gltf_next_index` reads an index into a `u32` without going through floats. Normalized and sparse data are resolved for you. Keep the asset alive and unchanged while a cursor is in use.

## Node transforms

`gltf_node_local(node)` gives a node's `Mat4`, and `gltf_node_trs` its translation, rotation and scale. `gltf_node_world(*asset, index)` multiplies from the root down, and `gltf_world_matrices` computes every node's at once (free it with `array_free`). `gltf_decompose` splits an affine matrix into translation, quaternion and scale, returning false for a projection, a zero scale or shear. World matrices need a validated asset, so run `gltf_validate` on one you built by hand.

## Extensions

`gltf_extension(*object.extensions, "KHR_materials_ior", Gltf_Ior)` decodes an extension object into a struct and returns the value, whether it was there and an error for a badly typed one.

| Extension | Struct |
| --- | --- |
| `KHR_materials_emissive_strength` | `Gltf_Emissive_Strength` |
| `KHR_materials_ior` | `Gltf_Ior` |
| `KHR_materials_transmission` | `Gltf_Transmission` |
| `KHR_materials_clearcoat` | `Gltf_Clearcoat` |
| `KHR_materials_sheen` | `Gltf_Sheen` |
| `KHR_materials_specular` | `Gltf_Specular` |
| `KHR_materials_volume` | `Gltf_Volume` (an unset `attenuation_distance` means infinity) |
| `KHR_materials_iridescence` | `Gltf_Iridescence` |
| `KHR_materials_anisotropy` | `Gltf_Anisotropy` |
| `KHR_materials_unlit` | `Gltf_Unlit` (no properties) |
| `KHR_texture_transform` | `Gltf_Texture_Transform` |
| `KHR_lights_punctual` | `Gltf_Lights` on the document, `Gltf_Node_Light` on a node |

Read other extensions with `get`, and `free` decoded structs that hold pointers (texture infos and lights). The struct you get is a copy: `gltf_set_extension` writes an edit back. Before writing a file that uses an extension the asset didn't have, declare it with `gltf_use_extension`, or writing fails. `gltf_remove_extension` removes one from an object, and `gltf_remove_extensions` from a slice of objects.

## Writing

`gltf_write(*asset)` produces JSON with the buffers embedded as data URIs, and `gltf_write(*asset, true)` produces GLB. Image URIs are left as they are, and you free the bytes.

An asset built by hand may borrow its strings and arrays for `gltf_validate` and `gltf_write`. Call `gltf_free` on it only if the document holds allocated ones.

## Limits

`Gltf_Options` can be passed to loading, validating and writing.

| Limit | Default |
| --- | --- |
| Document and container | 64 MiB |
| Resolved buffers and images | 512 MiB |
| Objects or accessor elements per count | 1,000,000 |
| JSON depth | 64 |

An image's width times height is also limited to a quarter of the remaining byte budget.

## Credits

The structures and names follow the glTF 2.0 specification of the Khronos Group, and the tests use the Khronos sample models and validator fixtures. See [Third-party material](../third-party.md).
