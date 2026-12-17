// test: only(.WINDOWS) timeout(30)
// Reads values every Windows install has, then creates, reads back, enumerates and deletes
// a key under HKCU\Software\JacketTest.
#import "Basic";
#import "String";
W :: #import "Windows";

check :: (condition: bool, what: string) {
    if !condition {
        print("FAIL: %\n", what);
        exit(1);
    }
}

main :: () {
    // Values that exist on every Windows install.
    name: [128] u8;
    size: u32 = 128;
    status := W.RegGetValueA(W.HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", "ProductName", W.RRF_RT_REG_SZ, null, name.data, *size);

    check(status == W.ERROR_SUCCESS, "read ProductName");
    product := string.{ count = cast(s64) size - 1, data = name.data };

    check(begins_with(product, "Windows"), "ProductName starts with Windows");
    print("product name: Windows\n");

    build: u32;
    build_size: u32 = 4;

    status = W.RegGetValueA(W.HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", "CurrentMajorVersionNumber", W.RRF_RT_REG_DWORD, null, *build, *build_size);
    check(status == W.ERROR_SUCCESS, "read CurrentMajorVersionNumber");
    print("major version: %\n", build);

    missing: u32;
    missing_size: u32 = 4;

    status = W.RegGetValueA(W.HKEY_CURRENT_USER, "Software\\JacketTest\\DoesNotExist", "x", W.RRF_RT_REG_DWORD, null, *missing, *missing_size);
    check(status == W.ERROR_FILE_NOT_FOUND, "a missing key reports ERROR_FILE_NOT_FOUND");
    print("missing key: file not found\n");

    // Create, write, read back, enumerate, delete.
    W.RegDeleteKeyA(W.HKEY_CURRENT_USER, "Software\\JacketTest\\child");
    W.RegDeleteKeyA(W.HKEY_CURRENT_USER, "Software\\JacketTest");

    key: W.HKEY;

    check(W.RegCreateKeyExA(W.HKEY_CURRENT_USER, "Software\\JacketTest", 0, null, 0, W.KEY_WRITE | W.KEY_READ, null, *key, null) == W.ERROR_SUCCESS, "create the test key");
    text := "hello registry\0";

    check(W.RegSetValueExA(key, "text", 0, W.REG_SZ, text.data, cast(u32) text.count) == W.ERROR_SUCCESS, "write a string");
    number: u32 = 0x1badcafe;

    check(W.RegSetValueExA(key, "number", 0, W.REG_DWORD, cast(*u8) *number, 4) == W.ERROR_SUCCESS, "write a dword");
    child: W.HKEY;

    check(W.RegCreateKeyExA(key, "child", 0, null, 0, W.KEY_WRITE, null, *child, null) == W.ERROR_SUCCESS, "create a child key");
    W.RegCloseKey(child);
    W.RegCloseKey(key);

    read_text: [64] u8;
    read_size: u32 = 64;

    check(W.RegGetValueA(W.HKEY_CURRENT_USER, "Software\\JacketTest", "text", W.RRF_RT_REG_SZ, null, read_text.data, *read_size) == W.ERROR_SUCCESS, "read the string back");
    print("string: %\n", string.{ count = cast(s64) read_size - 1, data = read_text.data });

    read_number: u32;
    read_number_size: u32 = 4;

    check(W.RegGetValueA(W.HKEY_CURRENT_USER, "Software\\JacketTest", "number", W.RRF_RT_REG_DWORD, null, *read_number, *read_number_size) == W.ERROR_SUCCESS, "read the dword back");
    print("dword: 0x%\n", formatInt(read_number, base = 16));

    // The wide-character open and query agree with the narrow read.
    wide_key: W.HKEY;
    path := "Software\\JacketTest";
    wide_path: [32] u16;

    for 0..path.count - 1 wide_path[it] = path[it];

    check(W.RegOpenKeyExW(W.HKEY_CURRENT_USER, wide_path.data, 0, W.KEY_READ, *wide_key) == W.ERROR_SUCCESS, "RegOpenKeyExW");
    wide_name: [7] u16 = .[110, 117, 109, 98, 101, 114, 0];
    wide_value: u32;
    wide_size: u32 = 4;
    wide_type: u32;

    check(W.RegQueryValueExW(wide_key, wide_name.data, null, *wide_type, cast(*u8) *wide_value, *wide_size) == W.ERROR_SUCCESS, "RegQueryValueExW");
    print("wide dword: 0x% type %\n", formatInt(wide_value, base = 16), wide_type);

    entry: [64] u8;
    entry_size: u32 = 64;

    check(W.RegEnumKeyExA(wide_key, 0, entry.data, *entry_size, null, null, null, null) == W.ERROR_SUCCESS, "enumerate the child key");
    print("child key: %\n", string.{ count = cast(s64) entry_size, data = entry.data });
    entry_size = 64;
    check(W.RegEnumKeyExA(wide_key, 1, entry.data, *entry_size, null, null, null, null) == W.ERROR_NO_MORE_ITEMS, "enumeration ends");
    W.RegCloseKey(wide_key);

    check(W.RegDeleteKeyA(W.HKEY_CURRENT_USER, "Software\\JacketTest\\child") == W.ERROR_SUCCESS, "delete the child key");
    check(W.RegDeleteKeyA(W.HKEY_CURRENT_USER, "Software\\JacketTest") == W.ERROR_SUCCESS, "delete the test key");
    status = W.RegGetValueA(W.HKEY_CURRENT_USER, "Software\\JacketTest", "text", W.RRF_RT_REG_SZ, null, read_text.data, *read_size);
    check(status == W.ERROR_FILE_NOT_FOUND, "the deleted key is gone");
    print("deleted\n");
}

// Ours: Windows registry binding
//= stdout
//| product name: Windows
//| major version: 10
//| missing key: file not found
//| string: hello registry
//| dword: 0x1badcafe
//| wide dword: 0x1badcafe type 4
//| child key: child
//| deleted
