#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Namespace URI of the `android:` attributes in a manifest.
ANDROID_XML_SCHEMA :: "http://schemas.android.com/apk/res/android";

// Marks an absent string-pool reference in binary XML.
DUMMY_U32 :: 0xffffffff;

// Value of `android:launchMode="singleTask"`.
LAUNCH_MODE_SINGLE_TASK :: 2;

// When true, reading a binary manifest prints why an input was rejected.
__debug_manifest_reading := false;

// An index into a manifest's string pool; `DUMMY_U32` means none.
ResStringPool_ref :: struct {
    index: u32;
}

// A typed attribute value. `size` is always 8 and `res0` always 0.
Res_value :: struct {
    size: u16;
    res0: u8;
    dataType: u8;
    data: u32;
}

// One attribute of an XML element in a binary manifest.
ResXMLTree_attribute :: struct {
    ns: ResStringPool_ref;
    name: ResStringPool_ref;
    rawValue: ResStringPool_ref;
    typedValue: Res_value;
}

// A parsed binary `AndroidManifest.xml`. `read_binary_manifest_from_memory` and the other readers fill it;
// [deinit] frees it.
Tc_Android_Manifest_Binary :: struct {
    // One start or end tag.
    Xml_Element :: struct {
        kind: enum {
            START;
            END;
        };
        name: string;
        // Empty for an end tag.
        attributes: [] ResXMLTree_attribute;
    }

    // The bytes the manifest was read from. Freed by [deinit] only when `free_data_on_deinit` is set.
    raw_data: string;
    free_data_on_deinit: bool;
    string_pool: [] string;
    // Framework resource id of each string that names an attribute, 0 for the rest.
    resource_ids: [] u32;
    // The `android` prefix and its namespace URI, empty when the manifest does not declare them.
    android_namespace: struct {
        prefix: string;
        uri: string;
    };
    elements: [..] Xml_Element;
}
