// test: only(.WINDOWS)
// Reviewed windows-registry.md; private test setup and cleanup only.
#import "Basic";
W :: #import "Windows";
U :: #import "Windows_Utf8";

main :: () {
    #if OS == .WINDOWS {
        root: W.HKEY;
        status := W.RegOpenCurrentUser(W.KEY_READ | W.KEY_WRITE, *root);

        assert(status == 0 && root != null);
        path := sprint("Software\\CleanroomRegistryTest-%", W.GetCurrentProcessId());

        defer free(path);
        wide, wide_valid, wide_bytes := U.utf8_to_wide(path);

        assert(wide_valid && wide != null && wide_bytes > 0);
        defer free(wide);
        key: W.HKEY;
        disposition: u32;

        status = W.RegCreateKeyExW(root, wide, 0, null, 1, W.KEY_READ | W.KEY_WRITE, null, *key, *disposition);
        assert(status == 0 && disposition == 1 && key != null);
        name, name_valid, name_bytes := U.utf8_to_wide("sample");

        assert(name_valid && name != null && name_bytes == 12);
        defer free(name);
        value: u32 = 0x89abcdef;

        status = W.RegSetValueExW(key, name, 0, 4, cast(*u8) *value, 4);
        assert(status == 0);

        read: W.HKEY;

        // Open through the predefined key, which is sign-extended as in C.
        status = W.RegOpenKeyExW(W.HKEY_CURRENT_USER, wide, 0, W.KEY_READ, *read);
        assert(status == 0 && read != null);
        count: u32;
        kind: u32;

        status = W.RegQueryValueExW(read, name, null, *kind, null, *count);
        assert(status == 0 && kind == 4 && count == 4);
        received: u32;

        count = 1;
        status = W.RegQueryValueExW(read, name, null, *kind, cast(*u8) *received, *count);
        assert(status == 234 && count == 4);
        status = W.RegQueryValueExW(read, name, null, *kind, cast(*u8) *received, *count);
        assert(status == 0 && received == value);
        status = W.RegCloseKey(read);
        assert(status == 0);

        narrow := temp_c_string(path);

        status = W.RegOpenKeyExA(W.HKEY_CURRENT_USER, narrow, 0, W.KEY_READ, *read);
        assert(status == 0 && read != null);
        count = 4;
        status = W.RegQueryValueExA(read, temp_c_string("sample"), null, *kind, cast(*u8) *received, *count);
        assert(status == 0 && kind == 4 && count == 4 && received == value);
        status = W.RegCloseKey(read);
        assert(status == 0);
        count = 4;
        received = 0;
        status = W.RegGetValueA(W.HKEY_CURRENT_USER, narrow, temp_c_string("sample"), W.RRF_RT_REG_DWORD, *kind, *received, *count);
        assert(status == 0 && kind == 4 && count == 4 && received == value);
        child: W.HKEY;
        child_name, child_valid, child_bytes := U.utf8_to_wide("child");

        assert(child_valid && child_name != null && child_bytes == 10);
        defer free(child_name);
        status = W.RegCreateKeyExW(key, child_name, 0, null, 1, W.KEY_READ, null, *child, *disposition);
        assert(status == 0 && disposition == 1);
        status = W.RegCloseKey(child);
        assert(status == 0);
        buffer: [32] u8;

        count = buffer.count;
        written: W.FILETIME;

        status = W.RegEnumKeyExA(key, 0, buffer.data, *count, null, null, null, *written);
        assert(status == 0 && count == 5 && to_string(buffer.data) == "child");
        status = W.RegDeleteTreeW(key, child_name);
        assert(status == 0);
        status = W.RegCloseKey(key);
        assert(status == 0);
        status = W.RegDeleteTreeW(root, wide);
        assert(status == 0);
        status = W.RegOpenKeyExW(root, wide, 0, W.KEY_READ, *read);
        assert(status == 2);
        status = W.RegCloseKey(root);
        assert(status == 0);
        print("ok\n");
    } else assert(false, "Registry execution requires actual Windows");
}

//= exit 0
