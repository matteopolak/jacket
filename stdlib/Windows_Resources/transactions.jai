#scope_module

write_icon_resources :: (filename: string, icon: string, group_id: u16, first_image_id: u16, language: u16, delete_existing: bool) -> bool {
    valid, directory := Icon_Directory.inspect(icon);
    if !valid return diagnostic(filename, "invalid ICO directory");

    defer Icon_Directory.release(*directory);
    group_ok, group := Icon_Directory.make_group(directory, first_image_id);
    if !group_ok return diagnostic(filename, "icon resource ID range or allocation failed");

    defer B.free(group);

    // ICO frame offsets need not be DWORD aligned. Keep aligned SDK payload copies
    // alive through EndUpdateResource, independently of the caller's borrowed file.
    payloads := ([] string).{ directory.images.count, cast(*string) B.alloc(directory.images.count * size_of(string)) };
    if !payloads.data return diagnostic(filename, "icon payload allocation failed");

    memset(payloads.data, 0, payloads.count * size_of(string));

    defer {
        for payload: payloads B.free(payload);
        B.array_free(payloads);
    }

    for image, index: directory.images {
        payloads[index] = B.alloc_string(image.bytes.count);
        if !payloads[index].data return diagnostic(filename, "icon payload allocation failed");
        memcpy(payloads[index].data, image.bytes.data, image.bytes.count);
    }

    path := Paths.to_utf16(filename);
    if !path return diagnostic(filename, "invalid UTF-8 executable path or allocation failed");

    defer B.free(path);
    delete_flag := cast(Windows_Api.BOOL) 0;
    if delete_existing delete_flag = 1;

    transaction := BeginUpdateResourceW(path, delete_flag);
    if !transaction return native_error(filename, "BeginUpdateResourceW");

    for payload, index: payloads {
        if UpdateResourceW(transaction, resource_id(3), resource_id(cast(u16) (first_image_id + index)), language, payload.data, cast(u32) payload.count) == 0 {
            native_error(filename, "UpdateResourceW RT_ICON");
            discard(transaction, filename);
            return false;
        }
    }

    if UpdateResourceW(transaction, resource_id(14), resource_id(group_id), language, group.data, cast(u32) group.count) == 0 {
        native_error(filename, "UpdateResourceW RT_GROUP_ICON");
        discard(transaction, filename);
        return false;
    }

    if EndUpdateResourceW(transaction, 0) == 0 return native_error(filename, "EndUpdateResourceW commit");

    return true;
}

write_manifest_resource :: (filename: string, manifest: string, id: u16, language: u16) -> bool {
    if manifest.count <= 0 || manifest.count > 0xffffffff || !manifest.data return diagnostic(filename, "invalid manifest extent");

    path := Paths.to_utf16(filename);
    if !path return diagnostic(filename, "invalid UTF-8 executable path or allocation failed");

    defer B.free(path);
    transaction := BeginUpdateResourceW(path, 0);
    if !transaction return native_error(filename, "BeginUpdateResourceW");

    if UpdateResourceW(transaction, resource_id(24), resource_id(id), language, manifest.data, cast(u32) manifest.count) == 0 {
        native_error(filename, "UpdateResourceW RT_MANIFEST");
        discard(transaction, filename);
        return false;
    }

    if EndUpdateResourceW(transaction, 0) == 0 return native_error(filename, "EndUpdateResourceW commit");

    return true;
}

#scope_file
kernel :: #library,system "kernel32"; @native(external)
BeginUpdateResourceW :: (filename: Windows_Api.LPCWSTR, delete_existing: Windows_Api.BOOL) -> Windows_Api.HANDLE #foreign kernel;
UpdateResourceW :: (transaction: Windows_Api.HANDLE, resource_type: Windows_Api.LPCWSTR, name: Windows_Api.LPCWSTR, language: Windows_Api.WORD, data: *void, byte_count: Windows_Api.DWORD) -> Windows_Api.BOOL #foreign kernel;
EndUpdateResourceW :: (transaction: Windows_Api.HANDLE, discard_changes: Windows_Api.BOOL) -> Windows_Api.BOOL #foreign kernel;

resource_id :: (id: u16) -> Windows_Api.LPCWSTR {
    return cast(Windows_Api.LPCWSTR) cast(u64) id;
}

diagnostic :: (filename: string, message: string) -> bool {
    B.log_error("Resource update '%': %", filename, message);
    return false;
}

native_error :: (filename: string, operation: string) -> bool {
    code := Windows_Api.GetLastError();
    B.log_error("Resource update '%': % failed (Win32 error %)", filename, operation, code);
    return false;
}

discard :: (transaction: Windows_Api.HANDLE, filename: string) {
    if EndUpdateResourceW(transaction, 1) == 0 native_error(filename, "EndUpdateResourceW discard");
}
