#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_export
// Writes the binary manifest for `c` to `out`. Returns false when the settings are invalid or encoding fails.
//
// A `c.android_manifest` that is already binary XML is validated and copied unchanged; otherwise the manifest
// is generated from the other settings.
encode_binary_manifest :: (out: *String_Builder, c: Android_Project_Config) -> bool {
    if c.app_id.count == 0 || c.version_code < 0 || c.min_sdk_level < 1 || c.target_sdk_level < c.min_sdk_level return false;

    if c.android_manifest.count > 0 {
        ok, manifest := binary_manifest_from_bytes(c.android_manifest);
        if !ok return false;

        defer binary_manifest_release(*manifest);
        append(out, c.android_manifest);

        return !out.failed;
    }

    enc: Manifest_Encoder;

    defer array_free(enc.strings);
    defer array_free(enc.ids);
    defer array_free(enc.pending);
    defer free_buffers(*enc.nodes);

    put_namespace(*enc, CHUNK_NAMESPACE_START);
    add_attribute(*enc, "package", c.app_id, android = false);
    add_attribute(*enc, "versionCode", kind = VALUE_INT, data = cast(u32) c.version_code);
    add_attribute(*enc, "versionName", c.version_name);
    open_element(*enc, "manifest");
    add_attribute(*enc, "minSdkVersion", kind = VALUE_INT, data = cast(u32) c.min_sdk_level);
    add_attribute(*enc, "targetSdkVersion", kind = VALUE_INT, data = cast(u32) c.target_sdk_level);
    add_leaf_element(*enc, "uses-sdk");

    for permission: c.permissions {
        add_attribute(*enc, "name", permission);
        add_leaf_element(*enc, "uses-permission");
    }

    for feature: c.features {
        add_attribute(*enc, "name", feature.name);
        add_attribute(*enc, "required", kind = VALUE_BOOL, data = ifx feature.required then cast(u32) 0xffffffff else 0);
        add_leaf_element(*enc, "uses-feature");
    }

    add_attribute(*enc, "label", c.app_name);
    add_attribute(*enc, "hasCode", kind = VALUE_BOOL);
    add_attribute(*enc, "theme", kind = VALUE_REFERENCE, data = 0x01030000 | cast(u32) c.theme);
    open_element(*enc, "application");

    for metadata: c.application_meta_data {
        add_attribute(*enc, "name", metadata.name);
        add_attribute(*enc, "value", metadata.value);
        add_leaf_element(*enc, "meta-data");
    }

    if c.vr {
        add_attribute(*enc, "name", "com.oculus.intent.category.VR");
        add_attribute(*enc, "value", "vr_only");
        add_leaf_element(*enc, "meta-data");
    }

    if c.quest_enable_passthrough_splash {
        add_attribute(*enc, "name", "com.oculus.ossplash.passthrough_context");
        add_attribute(*enc, "value", "true");
        add_leaf_element(*enc, "meta-data");
    }

    add_attribute(*enc, "name", "android.app.NativeActivity");
    add_attribute(*enc, "exported", kind = VALUE_BOOL, data = 0xffffffff);
    add_attribute(*enc, "launchMode", kind = VALUE_INT, data = LAUNCH_MODE_SINGLE_TASK);
    add_attribute(*enc, "screenOrientation", kind = VALUE_INT, data = cast,no_check(u32) (cast(s32) c.screen_orientation - 1));
    add_attribute(*enc, "configChanges", kind = VALUE_HEX, data = 0x00000da0);
    open_element(*enc, "activity");
    add_attribute(*enc, "name", "android.app.lib_name");
    add_attribute(*enc, "value", c.lib_name);
    add_leaf_element(*enc, "meta-data");
    open_element(*enc, "intent-filter");
    add_attribute(*enc, "name", "android.intent.action.MAIN");
    add_leaf_element(*enc, "action");
    add_attribute(*enc, "name", "android.intent.category.LAUNCHER");
    add_leaf_element(*enc, "category");

    if c.vr {
        add_attribute(*enc, "name", "com.oculus.intent.category.VR");
        add_leaf_element(*enc, "category");
    }

    close_element(*enc, "intent-filter");
    close_element(*enc, "activity");
    close_element(*enc, "application");
    close_element(*enc, "manifest");
    put_namespace(*enc, CHUNK_NAMESPACE_END);

    // The string pool: one offset per string, and the strings themselves in UTF-8.
    pool: String_Builder;
    offsets: String_Builder;

    defer free_buffers(*pool);
    defer free_buffers(*offsets);

    for s: enc.strings {
        // The UTF-8 length prefix holds at most 15 bits.
        if s.count > 32767 return false;

        valid, units := utf16_unit_count(s);
        if !valid return false;

        put_u32(*offsets, cast(u32) builder_string_length(*pool));
        put_length_prefix(*pool, units);
        put_length_prefix(*pool, cast(u32) s.count);
        append(*pool, s);
        append(*pool, "\0");
    }

    while builder_string_length(*pool) % 4 != 0 append(*pool, "\0");

    pool_chunk_size := 28 + enc.strings.count * 4 + builder_string_length(*pool);
    total_size := 8 + pool_chunk_size + 8 + enc.ids.count * 4 + builder_string_length(*enc.nodes);

    if total_size > 0xffffffff || enc.nodes.failed || pool.failed || offsets.failed return false;

    put_chunk_header(out, CHUNK_DOCUMENT, 8, cast(u32) total_size);
    put_chunk_header(out, CHUNK_STRING_POOL, 28, cast(u32) pool_chunk_size);
    put_u32(out, cast(u32) enc.strings.count);
    put_u32(out, 0);
    put_u32(out, 0x100);
    put_u32(out, cast(u32) (28 + enc.strings.count * 4));
    put_u32(out, 0);
    offset_bytes := builder_to_string(*offsets);
    pool_bytes := builder_to_string(*pool);
    node_bytes := builder_to_string(*enc.nodes);

    defer free(offset_bytes);
    defer free(pool_bytes);
    defer free(node_bytes);
    append(out, offset_bytes);
    append(out, pool_bytes);
    put_chunk_header(out, CHUNK_RESOURCE_IDS, 8, cast(u32) (8 + enc.ids.count * 4));
    for id: enc.ids put_u32(out, id);

    append(out, node_bytes);

    return !out.failed;
}

#scope_file

// The state of one encoding run.
Manifest_Encoder :: struct {
    // The string pool, without duplicates, in order of first use.
    strings: [..] string;
    // The framework resource id for each pool string; 0 when it is not an android attribute name.
    ids: [..] u32;
    // Attributes added since the last element was opened.
    pending: [..] Xml_Attribute;
    // The encoded namespace and element chunks.
    nodes: String_Builder;
}

put_u16 :: (b: *String_Builder, v: u16) {
    bytes: [2] u8;
    bytes[0] = cast(u8) (v & 255);
    bytes[1] = cast(u8) (v >> 8);
    append(b, *bytes[0], 2);
}

put_u32 :: (b: *String_Builder, v: u32) {
    put_u16(b, cast(u16) (v & 65535));
    put_u16(b, cast(u16) (v >> 16));
}

put_chunk_header :: (b: *String_Builder, kind: u16, header_size: u16, size: u32) {
    put_u16(b, kind);
    put_u16(b, header_size);
    put_u32(b, size);
}

// Writes the 16-byte header shared by namespace and element chunks: line number 0 and no comment.
put_node_header :: (b: *String_Builder, kind: u16, size: u32) {
    put_chunk_header(b, kind, 16, size);
    put_u32(b, 0);
    put_u32(b, NO_STRING);
}

// Returns the pool index of `value`, adding the string if it is new.
intern :: (enc: *Manifest_Encoder, value: string) -> u32 {
    for s: enc.strings if s == value return cast(u32) it_index;
    array_add(*enc.strings, value);
    array_add(*enc.ids, 0);
    return cast(u32) (enc.strings.count - 1);
}

// The framework resource id of the android attribute `name`, or 0 when it is not one this encoder emits.
framework_attribute_id :: (name: string) -> u32 {
    if name == "theme" return 0x01010000;
    if name == "label" return 0x01010001;
    if name == "name" return 0x01010003;
    if name == "hasCode" return 0x0101000c;
    if name == "exported" return 0x01010010;
    if name == "launchMode" return 0x0101001d;
    if name == "screenOrientation" return 0x0101001e;
    if name == "configChanges" return 0x0101001f;
    if name == "value" return 0x01010024;
    if name == "minSdkVersion" return 0x0101020c;
    if name == "versionCode" return 0x0101021b;
    if name == "versionName" return 0x0101021c;
    if name == "targetSdkVersion" return 0x01010270;
    if name == "required" return 0x0101028e;

    return 0;
}

// Queues an attribute for the next element. A string attribute (`kind` VALUE_STRING) stores `value` in the
// pool; any other kind stores `data` directly. `android` false leaves the attribute outside the android namespace.
add_attribute :: (enc: *Manifest_Encoder, name: string, value := "", kind: u8 = VALUE_STRING, data: u32 = 0, android := true) {
    attribute: Xml_Attribute;
    attribute.ns.index = NO_STRING;
    if android attribute.ns.index = intern(enc, ANDROID_NAMESPACE_URI);

    attribute.name.index = intern(enc, name);
    if android enc.ids[attribute.name.index] = framework_attribute_id(name);

    attribute.rawValue.index = NO_STRING;
    attribute.typedValue = .{ 8, 0, kind, data };

    if kind == VALUE_STRING {
        attribute.rawValue.index = intern(enc, value);
        attribute.typedValue.data = attribute.rawValue.index;
    }

    array_add(*enc.pending, attribute);
}

// Writes a start tag for `name` carrying the queued attributes, then clears the queue.
open_element :: (enc: *Manifest_Encoder, name: string) {
    b := *enc.nodes;

    put_node_header(b, CHUNK_ELEMENT_START, cast(u32) (36 + enc.pending.count * 20));
    put_u32(b, NO_STRING);
    put_u32(b, intern(enc, name));
    put_u16(b, 20);
    put_u16(b, 20);
    put_u16(b, cast(u16) enc.pending.count);
    put_u16(b, 0);
    put_u16(b, 0);
    put_u16(b, 0);

    // Attributes go out in order of resource id.
    for i: 0..enc.pending.count - 1 {
        for j: i + 1..enc.pending.count - 1 {
            if enc.ids[enc.pending[j].name.index] < enc.ids[enc.pending[i].name.index] {
                held := enc.pending[i];
                enc.pending[i] = enc.pending[j];
                enc.pending[j] = held;
            }
        }
    }

    for a: enc.pending {
        put_u32(b, a.ns.index);
        put_u32(b, a.name.index);
        put_u32(b, a.rawValue.index);
        put_u16(b, 8);
        put_u16(b, (cast(u16) a.typedValue.kind) << 8);
        put_u32(b, a.typedValue.data);
    }

    enc.pending.count = 0;
}

// Writes the end tag for `name`.
close_element :: (enc: *Manifest_Encoder, name: string) {
    put_node_header(*enc.nodes, CHUNK_ELEMENT_END, 24);
    put_u32(*enc.nodes, NO_STRING);
    put_u32(*enc.nodes, intern(enc, name));
}

// Writes an element with no children: its start tag followed at once by its end tag.
add_leaf_element :: (enc: *Manifest_Encoder, name: string) {
    open_element(enc, name);
    close_element(enc, name);
}

// Writes a namespace chunk, `kind` being CHUNK_NAMESPACE_START or CHUNK_NAMESPACE_END, for the `android` prefix.
put_namespace :: (enc: *Manifest_Encoder, kind: u16) {
    put_node_header(*enc.nodes, kind, 24);
    put_u32(*enc.nodes, intern(enc, "android"));
    put_u32(*enc.nodes, intern(enc, ANDROID_NAMESPACE_URI));
}

// Writes a UTF-8 string length: one byte below 128, otherwise two bytes with the top bit of the first set.
put_length_prefix :: (b: *String_Builder, length: u32) {
    bytes: [2] u8;

    if length < 128 {
        bytes[0] = cast(u8) length;
        append(b, *bytes[0], 1);
    } else {
        bytes[0] = cast(u8) ((length >> 8) | 0x80);
        bytes[1] = cast(u8) (length & 255);
        append(b, *bytes[0], 2);
    }
}
