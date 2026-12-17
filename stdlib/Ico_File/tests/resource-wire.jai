// Portable checked wire/version control. Real image resizing and file writes
// remain required in portable-data-resource with its caller-owned directory.
#import "Basic";
Icon_Directory :: #import "internal/resource-wire/icon-directory";
Wire_Integers :: #import "internal/resource-wire/integers";
Versions :: #import "internal/resource-wire/tool-versions";

main :: () {
    ok, version := Versions.parse_version("10.0.22621.0", 4);

    assert(ok && version[2] == 22621);
    old_ok, old := Versions.parse_version("10.0.9999.0", 4);

    assert(old_ok && Versions.is_later(version, old) && !Versions.is_later(old, version));
    bad_ok := Versions.parse_version("10.0.4294967296.0", 4);

    assert(!bad_ok);
    prefix_ok, prefixed := Versions.parse_version("winv6.3", 2, "winv");

    assert(prefix_ok && prefixed[0] == 6 && prefixed[1] == 3);

    // ICO directory with two opaque four-byte payloads. The wire reader checks
    // extents and resource IDs; image decoding belongs to the native control.
    data: [46] u8;
    wire := string.{ data.count, data.data };

    Wire_Integers.store_u16(data.data, 2, 1);
    Wire_Integers.store_u16(data.data, 4, 2);

    for index: 0..1 {
        entry := 6 + index * 16;
        data[entry] = 1;
        data[entry + 1] = 1;
        Wire_Integers.store_u16(data.data, entry + 4, 1);
        Wire_Integers.store_u16(data.data, entry + 6, 32);
        Wire_Integers.store_u32(data.data, entry + 8, 4);
        Wire_Integers.store_u32(data.data, entry + 12, cast(u32) (38 + index * 4));
        data[38 + index * 4] = cast(u8) (71 + index);
    }

    valid, directory := Icon_Directory.inspect(wire);

    assert(valid && directory.images.count == 2);
    assert(directory.images[0].bytes.data == data.data + 38);
    assert(directory.images[1].bytes[0] == 72);
    group_ok, group := Icon_Directory.make_group(directory, 65534);

    assert(group_ok && group.count == 34);
    assert(Wire_Integers.load_u16(group, 18) == 65534 && Wire_Integers.load_u16(group, 32) == 65535);
    free(group);
    overflow_ok, overflow := Icon_Directory.make_group(directory, 65535);

    assert(!overflow_ok && overflow.data == null);
    zero_ok, zero := Icon_Directory.make_group(directory, 0);

    assert(zero_ok && Wire_Integers.load_u16(zero, 18) == 0 && Wire_Integers.load_u16(zero, 32) == 1);
    free(zero);
    Icon_Directory.release(*directory);
    assert(directory.images.count == 0 && directory.images.data == null);
    assert(data[38] == 71); // Releasing the views does not own the input bytes.

    for prefix: 0..45 {
        truncated_ok, truncated := Icon_Directory.inspect(.{ prefix, data.data });
        assert(!truncated_ok && truncated.images.count == 0);
    }

    Wire_Integers.store_u32(data.data, 18, 0xffffffff);
    invalid_ok, invalid := Icon_Directory.inspect(wire);

    assert(!invalid_ok && invalid.images.count == 0);
    Wire_Integers.store_u32(data.data, 18, 6);
    invalid_ok, invalid = Icon_Directory.inspect(wire);
    assert(!invalid_ok && invalid.images.count == 0);
    print("ok\n");
}

// Ours: Jacket resource encoding
//= exit 0
