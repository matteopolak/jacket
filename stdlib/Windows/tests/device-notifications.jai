// test: only(.WINDOWS)
#import "Basic";
W :: #import "Windows";
Devices :: #import "internal/input/windows-devices";
WC :: #import "Window_Creation";

user32 :: #library,system "user32";
send_message :: (window: W.HWND, message: u32, wparam: W.WPARAM, lparam: W.LPARAM) -> s64 #foreign user32 "SendMessageW";

Packet :: struct {
    header: W.DEV_BROADCAST_HDR;
    class_guid: W.GUID;
    name: [128] u16;
}

calls: int;
expected_connect: bool;
expected_xbox: bool;

changed :: (path: *u16, connect: bool, is_xbox: bool) {
    // The window is registered for the system's own HID and Xbox notifications, so a machine that
    // plugs or removes a device while this runs (a CI runner's virtual devices do) delivers real ones
    // through the same callback. Their interface paths start with `\\?\`; this test's packets never do.
    if path[0] == #char "\\" return;

    // Windows may hand the window procedure a copy of the packet, so the path is checked by its
    // contents, not its address.
    units: [..] u16;

    for 0..63 {
        if path[it] == 0 break;
        array_add(*units, path[it]);
    }

    assert(units.count == 2 && units[0] == #char "C" && units[1] == 0x03bb, "path % is not the test packet's", units);
    assert(connect == expected_connect && is_xbox == expected_xbox, "connect % (want %), xbox % (want %)", connect, expected_connect, is_xbox, expected_xbox);
    calls += 1;
}

main :: () {
    window := WC.create_window(100, 80, "Native device notification regression");

    assert(window != null);
    defer assert(W.DestroyWindow(window) != 0);
    Devices.on_change = changed;
    defer Devices.on_change = null;
    packet: Packet;
    packet.header.dbch_size = size_of(Packet);
    packet.header.dbch_devicetype = W.DBT_DEVTYP_DEVICEINTERFACE;
    packet.name[0] = #char "C";
    packet.name[1] = 0x03bb;

    for xbox: bool.[false, true] {
        packet.class_guid = W.GUID_DEVINTERFACE_HID;
        if xbox packet.class_guid = W.XBOX_GUID;

        expected_xbox = xbox;

        for connect: bool.[true, false] {
            expected_connect = connect;
            kind := W.DBT_DEVICEREMOVECOMPLETE;
            if connect kind = W.DBT_DEVICEARRIVAL;

            before := calls;

            send_message(window, W.WM_DEVICECHANGE, cast(W.WPARAM) kind, cast(W.LPARAM) *packet);
            assert(calls == before + 1);
        }
    }

    assert(calls == 4);

    // A system notification (an interface path starting `\\?\`) is delivered and not counted here.
    real: [8] u16 = .[#char "\\", #char "\\", #char "?", #char "\\", #char "H", #char "I", #char "D", 0];

    packet.class_guid = W.GUID_DEVINTERFACE_HID;
    for real packet.name[it_index] = it;

    send_message(window, W.WM_DEVICECHANGE, W.DBT_DEVICEARRIVAL, cast(W.LPARAM) *packet);
    assert(calls == 4);

    // Header/type/class/path validation must precede callback invocation.
    packet.header.dbch_size = size_of(W.DEV_BROADCAST_HDR);
    send_message(window, W.WM_DEVICECHANGE, W.DBT_DEVICEARRIVAL, cast(W.LPARAM) *packet);
    packet.header.dbch_size = size_of(Packet);
    packet.header.dbch_devicetype = 0;
    send_message(window, W.WM_DEVICECHANGE, W.DBT_DEVICEARRIVAL, cast(W.LPARAM) *packet);
    packet.header.dbch_devicetype = W.DBT_DEVTYP_DEVICEINTERFACE;
    packet.class_guid = .{};
    send_message(window, W.WM_DEVICECHANGE, W.DBT_DEVICEARRIVAL, cast(W.LPARAM) *packet);
    packet.class_guid = W.GUID_DEVINTERFACE_HID;
    for *unit: packet.name unit.* = #char "X";

    send_message(window, W.WM_DEVICECHANGE, W.DBT_DEVICEARRIVAL, cast(W.LPARAM) *packet);
    send_message(window, W.WM_DEVICECHANGE, W.DBT_DEVICEARRIVAL, 0);
    assert(calls == 4);
    print("ok\n");
}
