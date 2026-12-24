# Gltf

`Extensions/Gltf` loads and writes glTF 2.0 in JSON and GLB containers, with typed core structures and bounded access to buffers, and treats the file as hostile: sizes are limited, everything is validated before an accessor is read, and errors are returned with their place rather than exiting. Core validation rejects the pinned Khronos invalid fixtures. There's no renderer and no Draco or meshopt decompression. A file whose meshopt fallback buffer has no data fails with a `RESOLVE` error that names the extension.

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

## Loading and ownership

`gltf_load` takes the bytes as a `string` and returns an owned `Gltf_Asset` and a `Gltf_Error` whose `kind` is `.NONE` on success. A failed load releases what it had, `gltf_free` releases a successful one and `gltf_error_free` an error's message and path, both resetting their argument, `error_text(error)` gives one line to print, and core objects live in `asset.document`.

With no resolver the loader touches no file, so pass a `Gltf_Resolver.{ callback, user }` for external buffers and images. The callback takes a URI and a byte limit, which it must enforce while reading (the loader checks the result too), and returns bytes from `context.allocator`, also when it reports failure. `gltf_local_resolve` is one that stays inside a folder:

```jai fragment
folder := "assets/robot";
resolver := Gltf_Resolver.{ gltf_local_resolve, *folder };
asset, error := gltf_load(text, resolver);
```

It decodes percent escapes, rejects absolute paths, schemes and NULs, on Unix walks directory descriptors and refuses symlinks and `..` and on Windows checks the opened handle's final path against the folder's. It isn't available on wasm, where everything else works (GLB and data URIs included), so pass your own resolver or none.

## Types

The types come from `types.jai` using Json's typed decoding and its names and defaults. Optional indices are `Json_Field(u32)`, so leaving one out differs from index zero. The spec's closed sets are enums with its names and values (`Gltf_Component`, where `FLOAT` is 5126, `Gltf_Accessor_Type`, `Gltf_Mode`, `Gltf_Target`, `Gltf_Filter`, `Gltf_Wrap`, `Gltf_Alpha_Mode`, `Gltf_Interpolation`, `Gltf_Path` and `Gltf_Camera_Type`), numeric ones written as numbers and string ones as strings, with the spec's defaults. A value outside a set fails the load with a `JSON` error naming the field, as do `gltf_validate` and `gltf_write` for an asset built by hand. `Gltf_Path.POINTER` (KHR_animation_pointer) is accepted only with the extension object on the target. Unknown `extensions` and `extras` stay as owned `Json_Value`s, and a separate shape check rejects empty core arrays, null properties and undeclared extension objects before defaults would hide what was present.

## What loading checks

GLB headers, chunk order, alignment and lengths are checked first, then external or base64 `data:` buffers are resolved, then references, buffer spans, strides, matrix column padding, sparse indices, the node forest (iteratively), float accessor bounds in their storage precision, core attribute formats, indices, animation formats and camera projections. A file that lists `KHR_mesh_quantization` in `extensionsRequired` may also store positions, normals, tangents, texture coordinates and their morph targets as bytes and shorts; they read back as stored (normalized ones scaled to -1..1 or 0..1), and the node transform that scales them is the file's. Skin joint and weight attribute sets have to match, weights be nonnegative and sum to one across sets (integer-only sets exactly, after dequantization, and sets with floats within the specification's epsilon per nonzero weight), weighted joints distinct and indices valid for every skin using the mesh, and a scene holding a skinned node has to hold its joints. Inverse-bind matrices have to be affine, node matrices have orthogonal basis columns so they decompose into translation, rotation and scale (reflections and zero scales allowed), and one animation can't target the same node and path twice.

Each core image is then resolved and its header checked with [`Image`](image.md)`.read_image_info`, as Khronos's validator does: PNG and JPEG signatures and declared MIME types (data URIs included) must agree and the header must be valid. Pixels aren't decoded, so a damaged image with a good header still loads; call `decode_image` when you need them. With `KHR_texture_basisu` or `EXT_texture_webp` in `extensionsUsed`, KTX2 or WebP images load too, checked by their signature alone. Images that only an extension's own data names stay opaque, and `gltf_validate` checks the in-memory document and buffers only, images being checked by `gltf_load`.

## Reading accessors

`gltf_accessor(*asset, index)` returns a cursor over an asset `gltf_load` or `gltf_validate` has checked, without repeating the validation, and the asset must stay alive and unchanged while you use it. `gltf_next_floats(*cursor)` returns 16 `float32` lanes (use `cursor.components` of them, matrices column-major), whether there was an element and an error, clamping signed normalized minima to -1, merging sparse replacements in one forward pass and reading absent base storage as zero; the end returns false without an error. `gltf_next_index` reads unsigned scalars into `u32` without rounding through floats. `gltf_unpack_floats` reads a whole accessor into `count * components` floats, `gltf_unpack_vectors(*asset, i, Vec3)` a VEC2 to VEC4 one as [Linear](linear.md) vectors and `gltf_unpack_matrices(*asset, i, Mat4)` a MAT2 to MAT4 one as matrices, failing with `.INVALID` for another type, and you free the returned `data`.

## Node transforms

`gltf_node_local(node)` gives a `Mat4` from the node's `matrix` (column-major, as `Mat4` stores it) or its translation, rotation and scale, `gltf_node_trs` those three with identity for absent ones, splitting a matrix with `gltf_decompose` and returning false if it can't, `gltf_node_world(*asset, index)` multiplies from the root down, false for a bad index, and `gltf_world_matrices` gives every node's at one multiply each, freed with `array_free`. `gltf_decompose` splits an affine matrix into translation, quaternion and scale, a mirror being a negative x scale, and returns false for a projection, a zero scale or shear. Validation records each node's parent in `asset.parents`, so a world matrix walks only its ancestors; a failed `gltf_validate` clears that index and a hand-built asset has none until validated.

## Extensions

`gltf_extension(*object.extensions, "KHR_materials_ior", Gltf_Ior)` decodes a named extension object into a typed struct with Json's decoder, returning the value, whether it was there and a `.JSON` error for a mistyped one (path like `$.ior`, offset 0).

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

Read other extensions with `get`, and `free` the decoded structs that hold pointers (texture infos, lights). The decoded struct is a copy, so to keep an edit, `gltf_set_extension(*object.extensions, name, value)` encodes it back into the Json object, creating `extensions` if absent, and `gltf_write` writes the raw objects. An extension the asset didn't use before has to be listed with `gltf_use_extension(*asset, name)`, or writing fails with `.INVALID` because the output wouldn't load. `gltf_remove_extension(*asset, *object.extensions, name)` removes one, returning false if it wasn't there, and drops it from `extensionsUsed` and `extensionsRequired` once no object has it, which costs a pass over the asset (not when it never listed the extension) and ignores `extras`. `gltf_remove_extensions(*asset, objects, name)` strips it from a slice of objects in one pass and returns how many had it.

## Writing and limits

`gltf_write(*asset)` embeds buffers as JSON data URIs, and `gltf_write(*asset, true)` writes GLB with buffer zero in a padded BIN chunk and later buffers as data URIs, which keeps the indices that opaque extension payloads use. Image URIs are unchanged and you own the bytes. Assets built by hand may borrow strings and arrays for validating and writing; free such an asset with `gltf_free` only if the document holds allocated ones (`copy_string`), except `extensions_used` and `extensions_required`, which may be literals: `Gltf_Asset.owns_extension_lists`, set by `gltf_load`, says whether they're owned, and `gltf_use_extension` copies a borrowed list before changing it.

`Gltf_Options` defaults to 64 MiB of document and container bytes, 512 MiB of resolved buffer and image bytes, one million objects or accessor elements per count and JSON depth 64, and can be passed to loading, validating or writing. An image's width times height can't exceed a quarter of the remaining byte budget, capped by `Image.DEFAULT_MAX_PIXELS`, and embedded image bytes already count against the buffer budget.

## Other libraries

[kooparse/gltf_parser](https://github.com/kooparse/gltf_parser) is a Jai parser of about 1,600 lines, plus the `jaison` and `unicode_utils` modules it bundles, and [napina/jai_cgltf](https://github.com/napina/jai_cgltf) binds the C library cgltf 1.15, which its `build.jai` compiles as a separate step. This comparison is from reading their source; neither was built or run.

| Feature | Gltf | gltf_parser | jai_cgltf |
| --- | --- | --- | --- |
| Language and dependencies | pure Jai; `Extensions/Json`, `Image` | pure Jai; `jaison`, `unicode_utils` | C library built with a C++ compiler |
| `.gltf` and `.glb` | both | both; GLB must be one JSON chunk then one BIN chunk, one buffer | both |
| Data-URI buffers | yes, base64 decoded and bounds-checked | no, the URI is joined to the file path and read | yes |
| External buffers | via `Gltf_Resolver`, no filesystem unless supplied; `gltf_local_resolve` stays inside the folder | `gltf_load_buffers` joins the buffer URI to the file path, no escape check | `cgltf_load_buffers` reads the path next to the file, no escape check |
| Accessor reading | cursor: strides, normalized, sparse, matrices, `u32` indices; `gltf_unpack_floats` for a whole accessor | copies into a `[..]` of your type, cast per component; no sparse or normalized handling | `cgltf_accessor_unpack_floats` (sparse applied, normalized converted); `cgltf_accessor_read_float` reads one element, sparse included |
| Validation | full structural and semantic checks against the Khronos invalid fixtures | none; missing fields take defaults, a wrong JSON type asserts | `cgltf_validate`: accessors, views, meshes, indices, the node graph and animations; skin references are range-checked at parse |
| Errors | kind, message, byte offset, JSON pointer | log and `exit(-1)`, or `assert` | result code only |
| Extensions | `extensions` and `extras` kept as `Json_Value`; typed `gltf_extension` and `gltf_set_extension` for lights_punctual, texture_transform and the KHR_materials extensions emissive_strength, ior, transmission, clearcoat, sheen, specular, volume, iridescence, anisotropy and unlit | typed: lights_punctual, emissive_strength, ior, transmission, texture_transform | typed: lights, texture_transform, 13 KHR_materials_*, variants, Draco/meshopt/basisu/webp records, mesh_gpu_instancing |
| Animation, skins | yes, validated; KHR_animation_pointer accepted | yes | yes |
| Morph targets | yes, validated | not parsed | yes |
| Cameras, lights | cameras typed and validated; lights typed (KHR_lights_punctual) | both typed | both typed |
| Node transforms | `gltf_node_local`, `gltf_node_trs`, `gltf_node_world`, `gltf_world_matrices` and `gltf_decompose`, as `Extensions/Linear` values | local and world matrices | local and world matrices |
| Writing | `gltf_write`, JSON or GLB | no | bound (`cgltf_write`, `cgltf_write_file`); its README says no write API |
| Limits on untrusted input | bytes, buffer bytes, object count, depth | none | none (only a JSON token count option) |
| Allocation | one owned `Gltf_Asset`, `context.allocator`; failed loads free themselves | arrays on the `GLTF_Data` allocator; accessor reads allocate temporary arrays | C `malloc` by default, the C library taking other allocators through `cgltf_memory_options`; `cgltf_free` |

## Credits

The structures and names follow the glTF 2.0 specification of the Khronos Group. The conformance tests read the Khronos sample models and validator fixtures from a pinned download into `target/`, none committed. See [Third-party material](../third-party.md).
