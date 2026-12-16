#import "Basic";
#import "Extensions/Meow_Portable";
#import "meow_hash";
F :: #import "File";
S :: #import "String";

main :: () {
    abc := hash_bytes(cast([] u8) "abc");

    assert(abc[0] == 0x19f773ec430acc3b && abc[1] == 0x5f6d236b424c9ab4);
    empty := hash_bytes(.[]);

    assert(empty[0] == 0x657ca02a5859c045 && empty[1] == 0x75a7b5550383265e);
    bytes: [8193] u8;
    for *bytes it.* = cast(u8) ((it_index * 37 + 11) & 255);

    // Both implementations receive the same exact input extent.
    for count: int.[1, 15, 16, 17, 31, 32, 33, 100, 255, 256, 257, 300, 511, 512, 700, 1000] {
        check_length(bytes.data, count);
    }

    // Exact logical lengths through Basic; native malloc-boundary coverage is in meow_hash/tests/exact.jai.
    for count: 0..513 check_length(bytes.data, count);
    for count: int.[1023, 1024, 1025, 4095, 4096, 4097, 8193] check_length(bytes.data, count);

    check_fixture();
    print("ok\n");
}

// Hashes `count` logical bytes; Basic may reserve alignment slack beyond them.
check_length :: (source: *u8, count: int) {
    exact := cast(*u8) alloc(max(count, 1));

    defer free(exact);
    memcpy(exact, source, count);

    portable := hash_bytes(([] u8).{ count, exact });

    // Bytes after the input must not matter.
    padded := cast(*u8) alloc(count + 32);

    defer free(padded);
    memset(padded, 0xA5, count + 32);
    memcpy(padded, source, count);
    again := hash_bytes(([] u8).{ count, padded });

    assert(portable[0] == again[0] && portable[1] == again[1]);

    #if CPU == .X64 {
        #asm { pxor hash:, hash; }
        MeowHash(MeowDefaultSeed, cast(u64) count, exact, hash);
        assert(portable[0] == MeowU64From(hash, 0) && portable[1] == MeowU64From(hash, 1));
        MeowHash(MeowDefaultSeed, cast(u64) count, padded, hash);
        assert(portable[0] == MeowU64From(hash, 0) && portable[1] == MeowU64From(hash, 1));
    }
}

read_le :: (p: *u8, count: int) -> u64 {
    result: u64;
    for 0..count - 1 result |= (cast(u64) p[it]) << (it * 8);
    return result;
}

check_fixture :: () {
    path := S.join(S.path_strip_filename(#file), "../../../meow_hash/tests/fixtures/vectors.bin");

    defer free(path);
    fixture, ok := F.read_entire_file(path);

    assert(ok && fixture.count == 96504);
    defer free(fixture);
    bytes := cast(*u8) fixture.data;
    input: [8192] u8;

    for *input it.* = cast(u8) ((it_index * 73 + 19) & 255);

    checked := 0;

    for record: 0..316 {
        p := bytes + 136 + record * 304;
        length := cast(int) read_le(p, 8);
        offset := cast(int) read_le(p + 8, 4);
        mode := read_le(p + 12, 4);

        // Modes 2/3 deliberately mutate the register API's shuffle/mask globals.
        if mode == 2 || mode == 3 continue;

        seed := MeowDefaultSeed;
        if mode == 1 seed[0] ^= 0x5A;
        if mode == 4 for 0..127 seed[it] = bytes[8 + it];

        digest := hash_bytes(([] u8).{ length, input.data + 32 + offset }, seed);

        assert(digest[0] == read_le(p + 16, 8) && digest[1] == read_le(p + 24, 8));
        checked += 1;
    }

    assert(checked == 312);
}

//= stdout
//| ok
