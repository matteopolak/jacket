// Values and records for the binary AndroidManifest.xml. Enum values are the numbers Android defines for
// the matching manifest attributes (ActivityInfo and the attribute resource enums); the binary XML
// records follow ResourceTypes.h.

USE_FULL_MODULE :: false;

// `android:installLocation`.
Android_Install_Location :: enum u32 {
    AUTO :: 0;
    INTERNAL_ONLY :: 1;
    PREFER_EXTERNAL :: 2;
}

// `android:launchMode="singleTask"`.
LAUNCH_MODE_SINGLE_TASK: u32 : 2;

// `android:screenOrientation`, numbered as ActivityInfo.SCREEN_ORIENTATION_*.
Android_Screen_Orientation_ :: enum s32 {
    UNSET :: -2;
    UNSPECIFIED :: -1;
    LANDSCAPE :: 0;
    PORTRAIT :: 1;
    USER :: 2;
    BEHIND :: 3;
    SENSOR :: 4;
    NOSENSOR :: 5;
    SENSOR_LANDSCAPE :: 6;
    SENSOR_PORTRAIT :: 7;
    REVERSE_LANDSCAPE :: 8;
    REVERSE_PORTRAIT :: 9;
    FULL_SENSOR :: 10;
    USER_LANDSCAPE :: 11;
    USER_PORTRAIT :: 12;
    FULL_USER :: 13;
    LOCKED :: 14;
}

// The namespace of the `android:` attributes.
ANDROID_XML_SCHEMA :: "http://schemas.android.com/apk/res/android";

// The string-pool index that means "no string".
DUMMY_U32: u32 : 0xffffffff;

// Set to true to print why a binary manifest was rejected.
__debug_manifest_reading := false;

// An index into a binary XML file's string pool.
ResStringPool_ref :: struct {
    index: u32;
}

// A typed attribute value: `dataType` says how to read `data` (3 is a string-pool index).
Res_value :: struct {
    size: u16;
    res0: u8;
    dataType: u8;
    data: u32;
}

// An attribute of a start-element record, 20 bytes in the file.
ResXMLTree_attribute :: struct #no_padding {
    ns: ResStringPool_ref;
    name: ResStringPool_ref;
    rawValue: ResStringPool_ref;
    typedValue: Res_value;
}

// A parsed binary manifest. The strings in `string_pool` and the attributes point into `raw_data`.
Android_Manifest_Binary :: struct {
    raw_data: string;
    free_data_on_deinit := false;

    string_pool: [] string;
    resource_ids: [] u32;

    Xml_Namespace :: struct {
        prefix: string;
        uri: string;
    }

    android_namespace: Xml_Namespace;

    Xml_Element :: struct {
        kind: enum {
            START;
            END;
        }

        name: string;
        attributes: [] ResXMLTree_attribute;
    }

    elements: [..] Xml_Element;
}
