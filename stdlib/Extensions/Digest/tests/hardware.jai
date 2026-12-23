// The checksums that run on the processor's instructions agree with the ordinary code, which is
// what runs at compile time, on inputs of many lengths and starting addresses, fed whole and in
// pieces.
//
// Ours: the checksums of Extensions/Digest, computed two ways
#import "Basic";
#import "Extensions/Digest";

CASES :: 64;
SIZE :: 4096;

input :: () -> [SIZE] u8 {
    bytes: [SIZE] u8;
    x: u32 = 2463534242;

    for 0..SIZE - 1 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        bytes[it] = cast,trunc(u8) x;
    }

    return bytes;
}

// Every length up to 40, then longer ones.
length_of :: (n: int) -> int {
    if n < 41 return n;

    return (n - 40) * (n - 40) * 7;
}

sums :: () -> [CASES] u64 {
    bytes := input();
    out: [CASES] u64;

    for 0..CASES - 1 {
        // Every case starts at another alignment.
        out[it] = checksum(.CRC32C, array_view(cast([] u8) bytes, it % 17, length_of(it)));
    }

    return out;
}

ORDINARY :: #run sums();

main :: () {
    now := sums();
    expected := ORDINARY;
    bytes := input();

    for 0..CASES - 1 {
        length := length_of(it);

        assert(now[it] == expected[it], "CRC-32C of % bytes", length);

        // The same bytes in two pieces.
        data := array_view(cast([] u8) bytes, it % 17, length);
        state := begin(.CRC32C);

        update(*state, array_view(data, 0, length / 3));
        update(*state, array_view(data, length / 3));

        whole := digest(.CRC32C, data);

        assert(to_hex(finish(*state)) == to_hex(whole), "CRC-32C of % bytes in pieces", length);
    }

    print("ok\n");
}

//= stdout
//| ok
