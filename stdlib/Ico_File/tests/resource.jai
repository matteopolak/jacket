// test: args("$TEMP")
#import "Basic";
F :: #import "File";
I :: #import "Ico_File";
Icon_Directory :: #import "internal/resource-wire/icon-directory";
Wire_Integers :: #import "internal/resource-wire/integers";

#if OS == .WINDOWS {
    Public :: #import "Windows_Resources";

    #assert size_of(Public.ICONDIRENTRY) == 16;
}

Versions :: #import "internal/resource-wire/tool-versions";

main :: () {
    version_ok, version := Versions.parse_version("10.0.22621.0", 4);

    assert(version_ok && version[2] == 22621);
    old_ok, old := Versions.parse_version("10.0.9999.0", 4);

    assert(old_ok && Versions.is_later(version, old) && !Versions.is_later(old, version));
    bad_ok, _bad := Versions.parse_version("10.0.4294967296.0", 4);

    assert(!bad_ok);
    eight_ok, eight := Versions.parse_version("winv6.3", 2, "winv");

    assert(eight_ok && eight[0] == 6 && eight[1] == 3);

    args := get_command_line_arguments();

    assert(args.count == 2);
    pixels: [16 * 16 * 4] u8;

    for index: 0..16 * 16 - 1 {
        pixels[index * 4 + 0] = 50;
        pixels[index * 4 + 1] = 100;
        pixels[index * 4 + 2] = 150;
        pixels[index * 4 + 3] = 255;
    }

    icon := I.create_ico_file(16, 16, 4, pixels.data);

    defer free(icon);
    valid, directory := Icon_Directory.inspect(icon);

    assert(valid && directory.images.count == 5);
    defer Icon_Directory.release(*directory);
    assert(directory.images[0].bytes.data == icon.data + 86 && directory.images[0].bytes.count == I.get_total_bytes_for_size(4, 256));
    group_ok, group := Icon_Directory.make_group(directory, 1);

    assert(group_ok && group.count == 76);
    defer free(group);
    assert(Wire_Integers.load_u16(group, 4) == 5 && group[6] == 0 && group[7] == 0);
    assert(Wire_Integers.load_u32(group, 14) == cast(u32) I.get_total_bytes_for_size(4, 256) && Wire_Integers.load_u16(group, 18) == 1);
    path := sprint("%/group.bin", args[1]);

    defer free(path);
    assert(F.write_entire_file(path, group));
    path_icon := sprint("%/resource.ico", args[1]);

    defer free(path_icon);
    assert(F.write_entire_file(path_icon, icon));
    // Two real image payloads, independently assembled directory.
    combined := alloc_string(38 + 2 * (directory.images[0].bytes.count));

    defer free(combined);
    memset(combined.data, 0, combined.count);
    Wire_Integers.store_u16(combined.data, 2, 1);
    Wire_Integers.store_u16(combined.data, 4, 2);

    for index: 0..1 {
        memcpy(combined.data + 6 + 16 * index, icon.data + 6, 12);
        Wire_Integers.store_u32(combined.data, 18 + 16 * index, cast(u32) (38 + index * (directory.images[0].bytes.count)));
        memcpy(combined.data + 38 + index * (directory.images[0].bytes.count), icon.data + 86, directory.images[0].bytes.count);
    }

    two_ok, two := Icon_Directory.inspect(combined);

    assert(two_ok && two.images.count == 2);
    defer Icon_Directory.release(*two);
    last_ok, last := Icon_Directory.make_group(two, 65534);

    assert(last_ok && Wire_Integers.load_u16(last, 18) == 65534 && Wire_Integers.load_u16(last, 32) == 65535);
    free(last);
    overflow_ok, overflow := Icon_Directory.make_group(two, 65535);

    assert(!overflow_ok && overflow.data == null);
    zero_ok, zero := Icon_Directory.make_group(two, 0);

    assert(zero_ok && Wire_Integers.load_u16(zero, 18) == 0 && Wire_Integers.load_u16(zero, 32) == 1);
    free(zero);

    for prefix: 0..38 {
        truncated_ok, truncated := Icon_Directory.inspect(.{ prefix, combined.data });
        assert(!truncated_ok && truncated.images.count == 0);
    }

    tail_ok, tail := Icon_Directory.inspect(.{ combined.count - 1, combined.data });

    assert(!tail_ok && tail.images.count == 0);
    Wire_Integers.store_u32(combined.data, 18, 0xffffffff);
    invalid_ok, invalid := Icon_Directory.inspect(combined);

    assert(!invalid_ok && invalid.images.count == 0);
    Wire_Integers.store_u32(combined.data, 18, 6);
    invalid_ok, invalid = Icon_Directory.inspect(combined);
    assert(!invalid_ok && invalid.images.count == 0);
    print("ok\n");
}

// Cites: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:44:18], [@jblow-2018-02-05-compiler-debugging-february-3, 3:51:41]
//= exit 0
