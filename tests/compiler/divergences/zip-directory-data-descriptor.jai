// load_zip_directory reads an entry whose data descriptor flag (bit 3) is set: the central directory
// holds that entry's CRC and sizes, so the flag changes nothing a directory reader needs.

#import "Basic";
#import "File";
#import "Zip_File_Directory";

put16 :: (b: *[..] u8, v: u16) {
    array_add(b, cast(u8) (v & 0xff));
    array_add(b, cast(u8) (v >> 8));
}

put32 :: (b: *[..] u8, v: u32) {
    put16(b, cast(u16) (v & 0xffff));
    put16(b, cast(u16) (v >> 16));
}

main :: () {
    b: [..] u8;
    name := "a.txt";

    // The central directory record of one empty stored file.
    put32(*b, 0x02014b50);
    put16(*b, 20);
    put16(*b, 20);
    put16(*b, 8); // flag bit 3: the local header leaves CRC and sizes to a data descriptor
    put16(*b, 0);
    put16(*b, 0);
    put16(*b, 0);
    put32(*b, 0);
    put32(*b, 0);
    put32(*b, 0);
    put16(*b, cast(u16) name.count);
    put16(*b, 0);
    put16(*b, 0);
    put16(*b, 0);
    put16(*b, 0);
    put32(*b, 0);
    put32(*b, 0);
    for name array_add(*b, it);

    cd_size := b.count;

    // The end of central directory record.
    put32(*b, 0x06054b50);
    put16(*b, 0);
    put16(*b, 0);
    put16(*b, 1);
    put16(*b, 1);
    put32(*b, cast(u32) cd_size);
    put32(*b, 0);
    put16(*b, 0);

    path := "zip-directory-data-descriptor.tmp.zip";
    s: string;
    s.data = b.data;
    s.count = b.count;
    assert(write_entire_file(path, s));
    defer file_delete(path);
    ok, dir := load_zip_directory(path);

    print("success = % (want true)\n", ok);
    print("entries = % (want 1)\n", dir.entries.count);
    if dir.entries.count print("name = \"%\" flag = % (want \"a.txt\" 8)\n", dir.entries[0].filename, dir.entries[0].bit_flag);

    assert(ok);
    assert(dir.entries.count == 1);
    assert(dir.entries[0].filename == "a.txt" && dir.entries[0].bit_flag == 8);
    deinit(*dir);
    print("ok\n");
}
