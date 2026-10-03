#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Namespace URI of the `android:` attributes in a manifest.
ANDROID_NAMESPACE_URI :: "http://schemas.android.com/apk/res/android";

// The string-pool index that stands for "no string".
NO_STRING :: 0xffffffff;

// The integer behind `android:launchMode="singleTask"`.
LAUNCH_MODE_SINGLE_TASK :: 2;

// Chunk type codes of the binary XML format.
CHUNK_DOCUMENT: u16 : 3;
CHUNK_STRING_POOL: u16 : 1;
CHUNK_NAMESPACE_START: u16 : 0x100;
CHUNK_NAMESPACE_END: u16 : 0x101;
CHUNK_ELEMENT_START: u16 : 0x102;
CHUNK_ELEMENT_END: u16 : 0x103;
CHUNK_TEXT: u16 : 0x104;
CHUNK_RESOURCE_IDS: u16 : 0x180;

// Value type codes of a [Typed_Value].
VALUE_REFERENCE: u8 : 1;
VALUE_STRING: u8 : 3;
VALUE_INT: u8 : 0x10;
VALUE_HEX: u8 : 0x11;
VALUE_BOOL: u8 : 0x12;

// When true, reading a binary manifest prints the input that was rejected.
report_rejected_manifests := false;

// A position in a manifest's string pool; `NO_STRING` means none.
Pool_Ref :: struct {
    index: u32;
}

// A typed attribute value. `size` is always 8 and `unused` always 0.
Typed_Value :: struct {
    size: u16;
    unused: u8;
    kind: u8;
    data: u32;
}

// One attribute on an element of a binary manifest.
Xml_Attribute :: struct {
    ns: Pool_Ref;
    name: Pool_Ref;
    rawValue: Pool_Ref;
    typedValue: Typed_Value;
}

// A binary `AndroidManifest.xml` after parsing. `binary_manifest_from_bytes` and the other readers
// fill it in and [binary_manifest_release] frees it.
Binary_Manifest :: struct {
    // A start or an end tag.
    Xml_Element :: struct {
        kind: enum {
            START;
            END;
        };
        name: string;
        // Always empty for an end tag.
        attributes: [] Xml_Attribute;
    }

    // The bytes the manifest was parsed from. [binary_manifest_release] frees them only when `free_data_on_deinit` is set.
    raw_data: string;
    free_data_on_deinit: bool;
    string_pool: [] string;
    // The framework resource id of each pool string that names an attribute; 0 for every other string.
    resource_ids: [] u32;
    // The prefix bound to the android namespace and its URI; empty when the manifest declares neither.
    android_namespace: struct {
        prefix: string;
        uri: string;
    };
    elements: [..] Xml_Element;
}
