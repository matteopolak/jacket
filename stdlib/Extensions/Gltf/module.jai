// Loads, validates and writes glTF 2.0 assets (JSON text or binary GLB) within explicit limits. Nothing
// here touches the file system or network: external buffers and images come from a [Gltf_Resolver]
// you supply. Closed sets in the document are enums, such as
// `asset.document.accessors[0].component_type == .FLOAT` and `.type == .VEC3`.
//
// ```jai
// #import "Extensions/Gltf";
//
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"}}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// assert(asset.document.asset.version == "2.0");
// ```

// Which stage of loading or validating failed.
//
// ```jai
// _, error := gltf_load("{");
// assert(error.kind == .JSON);
// gltf_error_free(*error);
// ```
Gltf_Error_Kind :: enum {
    NONE;
    JSON; // the text is not valid JSON for the schema
    CONTAINER; // a malformed GLB header, chunk or binary buffer
    LIMIT; // a [Gltf_Options] bound was exceeded
    RESOLVE; // a buffer or image could not be fetched or was the wrong size
    INVALID; // the document breaks a glTF rule
}

// The outcome of a glTF operation; `kind` is `.NONE` on success. Release it with [gltf_error_free].
//
// ```jai
// _, error := gltf_load("glTF");
// assert(error.kind == .CONTAINER);
// gltf_error_free(*error);
// assert(error.message.count == 0);
// ```
Gltf_Error :: struct {
    kind: Gltf_Error_Kind;
    message: string;
    offset: s64; // byte offset in the input, when known
    path: string; // JSON pointer to the offending value, such as `/accessors/3`
}

// Limits that keep hostile input bounded; each is checked while loading.
//
// ```jai
// text := "{\"asset\":{\"version\":\"2.0\"}}";
// _, error := gltf_load(text, .{}, .{ max_size = 8 });
// assert(error.kind == .LIMIT);
// gltf_error_free(*error);
// ```
Gltf_Options :: struct {
    max_size: s64 = 64 * 1024 * 1024; // input bytes
    max_buffer_bytes: s64 = 512 * 1024 * 1024; // all buffers together, the values all accessors read from them, and the pairs of joints and weights meshes use
    max_count: s64 = 1000000; // objects in the whole document
    max_depth: s64 = 64; // JSON nesting
}

// Resolver results are owned allocations, including on failure. Never return more than limit.
Gltf_Resolve :: #type (user: *void, uri: string, limit: s64) -> string, bool;

// Fetches the external buffers and images of a document for [gltf_load]. `resolve` is called with
// `user`; leave it unset to refuse every URI except base64 `data:` ones.
//
// ```jai
// resolve :: (user: *void, uri: string, limit: s64) -> string, bool {
//     if uri != "data.bin" return "", false;
//     return copy_string("\x00\x00\x00\x00"), true; // owned by the loader
// }
//
// main :: () {
//     text := "{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":4,\"uri\":\"data.bin\"}]}";
//     asset, error := gltf_load(text, .{ resolve = resolve });
//     assert(error.kind == .NONE && asset.buffers[0].count == 4);
//     gltf_free(*asset);
// }
// ```
Gltf_Resolver :: struct {
    resolve: Gltf_Resolve;
    user: *void;
}

// A loaded asset: the decoded `document` plus the bytes of each of its buffers, in the document's
// order. Owned; release it with [gltf_free].
//
// An asset can also be built by hand, starting from `Gltf_Asset.{}`. [gltf_free] releases the
// document's strings and arrays as `free` does, so a hand-built document must hold allocated
// ones (use `copy_string`), with one exception: `extensions_used` and `extensions_required` may be
// literals. They are borrowed until [gltf_use_extension] or [gltf_remove_extension] changes them, which
// copies them into storage the asset owns.
//
// ```jai
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":4,\"uri\":\"data:application/octet-stream;base64,AAAAAA==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":4,\"target\":34962}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// assert(asset.document.buffers.count == 1);
// assert(asset.buffers[0].count == 4); // the bytes of buffer 0
// ```
Gltf_Asset :: struct {
    document: Gltf_Document;
    buffers: [..] string;
    parents: [..] s64; // each node's parent, or -1; built by validation for [gltf_node_world]
    owns_extension_lists: bool; // `extensions_used` and `extensions_required` are the asset's to free, not borrowed
}

// A position in an accessor's elements, for [gltf_next_floats] and [gltf_next_index]. Start one
// with [gltf_accessor]; the asset must outlive it and stay unchanged. `components` is the number
// of values per element.
//
// ```jai
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"scene\":0,\"scenes\":[{\"nodes\":[0]}],\"nodes\":[{\"mesh\":0}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0},\"indices\":1}]}],\"buffers\":[{\"byteLength\":42,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAABAAIA\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":36,\"target\":34962},{\"buffer\":0,\"byteOffset\":36,\"byteLength\":6,\"target\":34963}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[1,1,0]},{\"bufferView\":1,\"componentType\":5123,\"count\":3,\"type\":\"SCALAR\"}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// cursor, _ := gltf_accessor(*asset, 0);
// assert(cursor.components == 3); // a VEC3 element has three values
// ```
Gltf_Cursor :: struct {
    asset: *Gltf_Asset;
    accessor: s64;
    element: s64;
    sparse_element: s64;
    components: s64;
}

// Decode text or GLB bytes and validate before returning.
//
// ```jai
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"scene\":0,\"scenes\":[{\"nodes\":[0]}],\"nodes\":[{\"mesh\":0}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0},\"indices\":1}]}],\"buffers\":[{\"byteLength\":42,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAABAAIA\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":36,\"target\":34962},{\"buffer\":0,\"byteOffset\":36,\"byteLength\":6,\"target\":34963}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[1,1,0]},{\"bufferView\":1,\"componentType\":5123,\"count\":3,\"type\":\"SCALAR\"}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// assert(asset.document.meshes.count == 1);
// assert(asset.document.accessors[0].type == .VEC3);
//
// _, bad := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"children\":[3]}]}");
// assert(bad.kind == .INVALID);
// ```
gltf_load :: (bytes: string, resolver := Gltf_Resolver.{}, options := Gltf_Options.{}) -> Gltf_Asset, Gltf_Error {
    result: Gltf_Asset;
    if bytes.count > options.max_size || options.max_size < 0 || options.max_buffer_bytes < 0 || options.max_count < 0 || options.max_depth < 1 return result, failure(.LIMIT, "invalid limits or input too large", "/");

    text := bytes;
    bin: string;

    if bytes.count >= 4 && slice(bytes, 0, 4) == "glTF" {
        if bytes.count < 20 || word(bytes, 4, 4) != 2 || word(bytes, 8, 4) != bytes.count return result, failure(.CONTAINER, "invalid GLB header", "/", 0);

        at: s64 = 12;
        json_seen, bin_seen: bool;

        while at < bytes.count {
            if bytes.count - at < 8 return result, failure(.CONTAINER, "truncated chunk header", "/", at);

            length := cast(s64) word(bytes, at, 4);
            kind := word(bytes, at + 4, 4);

            if length % 4 != 0 || length > bytes.count - at - 8 return result, failure(.CONTAINER, "invalid chunk length or alignment", "/", at);

            chunk := slice(bytes, at + 8, length);

            if !json_seen && kind != 0x4e4f534a return result, failure(.CONTAINER, "JSON must be first", "/", at);

            if kind == 0x4e4f534a {
                if json_seen return result, failure(.CONTAINER, "duplicate JSON chunk", "/", at);
                text = chunk;
                json_seen = true;
            } else if kind == 0x004e4942 {
                if bin_seen || at != 20 + text.count return result, failure(.CONTAINER, "BIN must be second and unique", "/", at);
                bin = chunk;
                bin_seen = true;
            }

            at += 8 + length;
        }
    }

    opts := Json_Options.{ max_size = options.max_size, max_depth = options.max_depth };
    doc, je := from_json(Gltf_Document, text, opts);

    if je.kind != .NONE {
        e := failure(.JSON, je.message, tprint("/%", je.path), je.offset);
        return result, e;
    }

    result.document = doc;
    result.owns_extension_lists = true;
    shape, shape_error := from_json(Json_Value, text, opts);
    if shape_error.kind != .NONE {
        gltf_free(*result);
        e := failure(.JSON, shape_error.message, tprint("/%", shape_error.path), shape_error.offset);
        return .{}, e;
    }

    used: Table(string, bool);

    defer table_reset(*used);

    for name: doc.extensions_used {
        found, _ := table_find(*used, name);
        if found || !name.count {
            free_json(*shape);
            gltf_free(*result);
            return .{}, failure(.INVALID, "duplicate or empty extension name", "/extensionsUsed");
        }

        table_add(*used, name, true);
    }

    for name: doc.extensions_required {
        found, _ := table_find(*used, name);
        if !found {
            free_json(*shape);
            gltf_free(*result);
            return .{}, failure(.INVALID, "required extension is not used", "/extensionsRequired");
        }
    }

    shape_failure := check_shape(*shape, "", *used, options);

    free_json(*shape);

    if shape_failure.kind != .NONE {
        gltf_free(*result);
        return .{}, shape_failure;
    }

    total: s64;

    for b, i: doc.buffers {
        path := tprint("/buffers/%", i);

        if b.byte_length > options.max_buffer_bytes - total {
            gltf_free(*result);
            return .{}, failure(.LIMIT, "buffer budget exceeded", path);
        }

        data: string;
        ok := true;

        if !b.uri.count && meshopt_fallback(b) {
            gltf_free(*result);
            return .{}, failure(.RESOLVE, "the buffer holds no data to fall back on, and EXT_meshopt_compression is not decoded", path);
        }

        if !b.uri.count {
            if i != 0 || !bin.data || bin.count < b.byte_length || bin.count - b.byte_length > 3 {
                gltf_free(*result);
                return .{}, failure(.CONTAINER, "missing or incorrectly sized BIN", path);
            }

            data = copy_string(slice(bin, 0, b.byte_length));
        } else data, ok = resolve_resource(b.uri, resolver, options.max_buffer_bytes - total, false);

        if !ok || data.count < b.byte_length || data.count > options.max_buffer_bytes - total {
            free(data);
            gltf_free(*result);
            return .{}, failure(.RESOLVE, "buffer unavailable, short or over limit", path);
        }

        total += data.count;
        array_add(*result.buffers, data);
    }

    e := gltf_validate(*result, options);
    if e.kind != .NONE {
        gltf_free(*result);
        return .{}, e;
    }

    e = validate_images(*result, resolver, options, total);
    if e.kind != .NONE {
        gltf_free(*result);
        return .{}, e;
    }

    return result, .{};
}

// Release a loaded asset.
//
// ```jai
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":4,\"uri\":\"data:application/octet-stream;base64,AAAAAA==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":4,\"target\":34962}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// gltf_free(*asset);
// assert(asset.buffers.count == 0);
// ```
gltf_free :: (asset: *Gltf_Asset) {
    for asset.buffers free(it);

    array_free(asset.buffers);
    array_free(asset.parents);

    if !asset.owns_extension_lists {
        asset.document.extensions_used = .{};
        asset.document.extensions_required = .{};
    }

    free_json(*asset.document);
    asset.* = .{};
}

// The error as one line: `message (path)`, or `message at byte offset` when there is no path. The
// text is in temporary storage or is the error's own message, so use it before freeing the error.
//
// ```jai
// _, error := gltf_load("{\"asset\":{\"version\":\"1.0\"}}");
// assert(ends_with(error_text(error), "(/asset/version)"));
// gltf_error_free(*error);
// #import "String";
// ```
error_text :: (error: Gltf_Error) -> string {
    if error.kind == .NONE return "no error";

    if error.path.count return tprint("% (%)", error.message, error.path);

    if error.offset return tprint("% at byte %", error.message, error.offset);

    return error.message;
}

// Release an error's owned strings.
//
// ```jai
// _, error := gltf_load("{");
// assert(error.kind == .JSON);
// gltf_error_free(*error);
// assert(error.kind == .NONE);
// ```
gltf_error_free :: (error: *Gltf_Error) {
    free(error.message);
    free(error.path);
    error.* = .{};
}

#load "types.jai";
#load "schema.jai";
#load "validate.jai";
#load "accessor.jai";
#load "transform.jai";
#load "extensions.jai";
#load "write.jai";
#load "local.jai";

#scope_module
// A buffer marked as the stand-in that a loader without EXT_meshopt_compression may only skip.
meshopt_fallback :: (buffer: Gltf_Buffer) -> bool {
    extensions := buffer.extensions;
    compression := get(*extensions, "EXT_meshopt_compression");

    if !compression return false;

    marker := get(compression, "fallback");
    if !marker return false;

    value, ok := as_bool(marker);

    return ok && value;
}

failure :: (kind: Gltf_Error_Kind, message: string, path: string, offset: s64 = 0) -> Gltf_Error {
    return .{ kind, copy_string(message), offset, copy_string(path) };
}

word :: (bytes: string, offset: s64, size: s64) -> u32 {
    result: u32;
    for i: 0..size - 1 result |= (cast(u32) bytes[offset + i]) << (cast(u32) (8 * i));
    return result;
}

reference :: (value: Json_Field(u32)) -> s64 {
    if value.state == .SET return value.value;
    return -1;
}

#import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Hash_Table";
#import "Extensions/Json";
#import "Base64";
Text :: #import "Extensions/Text";

// One bounded URI path for both buffer and image resources.
resolve_resource :: (uri: string, resolver: Gltf_Resolver, limit: s64, image: bool) -> string, bool {
    if begins_with(uri, "data:") {
        comma := find_index_from_left(uri, #char ",");
        if comma < 0 return "", false;

        header := slice(uri, 0, comma);
        valid := ifx image then (header == "data:image/png;base64" || header == "data:image/jpeg;base64" || header == "data:image/ktx2;base64" || header == "data:image/webp;base64") else (header == "data:application/octet-stream;base64" || header == "data:application/gltf-buffer;base64");
        encoded := slice(uri, comma + 1, uri.count - comma - 1);

        if !valid || encoded.count / 4 * 3 - 2 > limit return "", false;

        return base64_decode(encoded);
    }

    if resolver.resolve return resolver.resolve(resolver.user, uri, limit);

    return "", false;
}

validate_images :: (asset: *Gltf_Asset, resolver: Gltf_Resolver, options: Gltf_Options, total: s64) -> Gltf_Error {
    types := image_types(*asset.document);

    for image, i: asset.document.images {
        p := tprint("/images/%", i);
        data: string;
        owned := image.uri.count != 0;

        defer if owned free(data);

        if owned {
            ok: bool;
            data, ok = resolve_resource(image.uri, resolver, options.max_buffer_bytes - total, true);
            if !ok || data.count > options.max_buffer_bytes - total return failure(.RESOLVE, "image unavailable or over limit", p);
            total += data.count;
        } else if image.buffer_view.state == .SET {
            view := asset.document.buffer_views[image.buffer_view.value];
            data = slice(asset.buffers[view.buffer], view.byte_offset, view.byte_length);
        } else continue; // Extension-only image sources remain opaque.

        mime := image_type(data);

        if !image_type_allowed(types, mime) || (image.mime_type.count && image.mime_type != mime) || (begins_with(image.uri, "data:") && !begins_with(image.uri, tprint("data:%;", mime))) return failure(.INVALID, "image format and MIME type must agree", p);

        // `Extensions/Image` reads neither extension format, so their signature is all that is checked.
        if mime != "image/png" && mime != "image/jpeg" continue;

        // Only the header is read, as the Khronos validator does; callers decode the pixels they use.
        _, failure_ok := Raster.read_image_info(cast([] u8) data, .{ max_pixels = min(Raster.DEFAULT_MAX_PIXELS, (options.max_buffer_bytes - total) / 4) });
        ok := failure_ok.kind == .NONE;
        message := Raster.error_text(failure_ok);

        if !ok return failure(.INVALID, message, p);
    }

    return .{};
}

// The media type the bytes' signature names, or "".
image_type :: (data: string) -> string {
    format := Raster.read_image_info(cast([] u8) data).format;

    if format == .PNG return "image/png";
    if format == .JPEG return "image/jpeg";
    if begins_with(data, "\xabKTX 20\xbb\r\n\x1a\n") return "image/ktx2";
    if data.count >= 12 && begins_with(data, "RIFF") && slice(data, 8, 4) == "WEBP" return "image/webp";

    return "";
}

Raster :: #import "Extensions/Image";
