Change_Proc :: #type (wide_path: *u16, connect: bool, is_xbox: bool);

// Called when a gamepad connects or disconnects, with the device path, whether it connected and whether it is an Xbox
// controller. Nothing is called while it is `null`.
on_change: Change_Proc;

decode :: (kind: u64, payload: *Windows_Api.DEV_BROADCAST_HDR, proc: Change_Proc) -> bool {
    if !proc || !payload return false;
    if kind != Windows_Api.DBT_DEVICEARRIVAL && kind != Windows_Api.DBT_DEVICEREMOVECOMPLETE return false;
    if payload.dbch_size < size_of(Windows_Api.DEV_BROADCAST_HDR) + size_of(Windows_Api.GUID) + 2 return false;
    if payload.dbch_devicetype != Windows_Api.DBT_DEVTYP_DEVICEINTERFACE return false;

    native := cast(*Windows_Api.DEV_BROADCAST_DEVICEINTERFACE_W) payload;
    xbox := same_guid(native.dbcc_classguid, Windows_Api.XBOX_GUID);

    if !xbox && !same_guid(native.dbcc_classguid, Windows_Api.GUID_DEVINTERFACE_HID) return false;

    name := native.dbcc_name.data;
    offset := cast(*u8) name - cast(*u8) payload;
    bytes := cast(int) payload.dbch_size - offset;

    if bytes < 2 || (bytes & 1) != 0 return false;

    terminated := false;

    for index: 0..bytes / 2 - 1 if name[index] == 0 {
        terminated = true;
        break;
    }

    if !terminated return false;

    // The native message owns this UTF-16 path until the synchronous callback
    // returns. Never keep its pointer in a module registry.
    proc(name, kind == Windows_Api.DBT_DEVICEARRIVAL, xbox);

    return true;
}

open :: (window: Windows_Api.HWND) -> bool {
    registration: Registration;
    registration.window = window;
    filter: Windows_Api.DEV_BROADCAST_DEVICEINTERFACE_W;
    filter.dbcc_size = size_of(Windows_Api.DEV_BROADCAST_DEVICEINTERFACE_W);
    filter.dbcc_devicetype = Windows_Api.DBT_DEVTYP_DEVICEINTERFACE;
    filter.dbcc_classguid = Windows_Api.GUID_DEVINTERFACE_HID;
    registration.hid = Windows_Api.RegisterDeviceNotificationW(window, *filter, Windows_Api.DEVICE_NOTIFY_WINDOW_HANDLE);
    if !registration.hid return false;

    filter.dbcc_classguid = Windows_Api.XBOX_GUID;
    registration.xbox = Windows_Api.RegisterDeviceNotificationW(window, *filter, Windows_Api.DEVICE_NOTIFY_WINDOW_HANDLE);
    if !registration.xbox {
        Basic.assert(unregister(registration.hid) != 0, "native HID registration rollback failed");
        return false;
    }

    if !registrations.allocator.proc registrations.allocator = context.default_allocator;

    Basic.array_add(*registrations, registration);

    return true;
}

close :: (window: Windows_Api.HWND) {
    for entry, index: registrations if entry.window == window {
        Basic.assert(unregister(entry.hid) != 0, "native HID notification unregistration failed");
        Basic.assert(unregister(entry.xbox) != 0, "native Xbox notification unregistration failed");
        Basic.array_unordered_remove_by_index(*registrations, index);
        return;
    }
}

#scope_module
Windows_Api :: #import "internal/bindings/windows-api";
Basic :: #import "Basic";

Registration :: struct {
    window: Windows_Api.HWND;
    hid, xbox: Windows_Api.HDEVNOTIFY;
}

registrations: [..] Registration;

user32 :: #library,system "user32"; @native(external)
unregister :: (handle: Windows_Api.HDEVNOTIFY) -> Windows_Api.BOOL #foreign user32 "UnregisterDeviceNotification";

same_guid :: (a: Windows_Api.GUID, b: Windows_Api.GUID) -> bool {
    if a.Data1 != b.Data1 || a.Data2 != b.Data2 || a.Data3 != b.Data3 return false;
    for byte, index: a.Data4 if byte != b.Data4[index] return false;
    return true;
}
