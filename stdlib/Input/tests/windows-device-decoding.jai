// test: only(.WINDOWS)
#import "Basic";
#load "../../internal/input/windows-devices/module.jai";

Packet :: struct {
    header: Windows_Api.DEV_BROADCAST_HDR;
    class_guid: Windows_Api.GUID;
    name: [8] u16;
}

calls: int;
expected: *u16;
expected_connect: bool;
expected_xbox: bool;

changed :: (path: *u16, connect: bool, is_xbox: bool) {
    assert(path == expected && connect == expected_connect && is_xbox == expected_xbox);
    assert(path[0] == 0x03bb && path[1] == 0);
    calls += 1;
}

main :: () {
    assert(size_of(Windows_Api.GUID) == 16 && size_of(Windows_Api.DEV_BROADCAST_HDR) == 12);
    packet: Packet;
    packet.header.dbch_size = size_of(Packet);
    packet.header.dbch_devicetype = Windows_Api.DBT_DEVTYP_DEVICEINTERFACE;
    packet.name[0] = 0x03bb;
    expected = packet.name.data;
    assert(cast(*u8) expected - cast(*u8) *packet == 28);

    for xbox: bool.[false, true] {
        packet.class_guid = Windows_Api.GUID_DEVINTERFACE_HID;
        if xbox packet.class_guid = Windows_Api.XBOX_GUID;

        expected_xbox = xbox;

        for connect: bool.[false, true] {
            expected_connect = connect;
            kind := Windows_Api.DBT_DEVICEREMOVECOMPLETE;
            if connect kind = Windows_Api.DBT_DEVICEARRIVAL;
            assert(decode(cast(u64) kind, *packet.header, changed));
        }
    }

    assert(calls == 4);

    for bytes: 0..29 {
        packet.header.dbch_size = cast(u32) bytes;
        assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, *packet.header, changed));
    }

    packet.header.dbch_size = 30;
    assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, *packet.header, changed));
    packet.header.dbch_size = 31;
    assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, *packet.header, changed));
    packet.header.dbch_size = size_of(Packet);
    packet.header.dbch_devicetype = 0;
    assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, *packet.header, changed));
    packet.header.dbch_devicetype = Windows_Api.DBT_DEVTYP_DEVICEINTERFACE;
    packet.class_guid = .{};
    assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, *packet.header, changed));
    packet.class_guid = Windows_Api.GUID_DEVINTERFACE_HID;
    packet.class_guid.Data4[7] = 0;
    assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, *packet.header, changed));
    packet.class_guid = Windows_Api.GUID_DEVINTERFACE_HID;
    assert(!decode(0, *packet.header, changed));
    assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, null, changed));
    assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, *packet.header, null));
    for *unit: packet.name unit.* = 0x03bb;

    assert(!decode(Windows_Api.DBT_DEVICEARRIVAL, *packet.header, changed));
    assert(calls == 4);
    print("ok\n");
}

// Ours: native input decoding glue
//= exit 0
