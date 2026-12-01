// get_wav_header fails unless the input holds a complete fmt chunk and a data chunk header.

#import "Basic";
#import "Wav_File";

put32 :: (b: *[..] u8, v: u32) {
    for 0..3 array_add(b, cast(u8) ((v >> (it * 8)) & 0xff));
}

put16 :: (b: *[..] u8, v: u16) {
    for 0..1 array_add(b, cast(u8) ((v >> (it * 8)) & 0xff));
}

tag :: (b: *[..] u8, s: string) {
    for s array_add(b, it);
}

main :: () {
    full: [..] u8;

    tag(*full, "RIFF");
    put32(*full, 36);
    tag(*full, "WAVE");
    tag(*full, "fmt ");
    put32(*full, 16);
    put16(*full, 1);
    put16(*full, 1);
    put32(*full, 8000);
    put32(*full, 16000);
    put16(*full, 2);
    put16(*full, 16);
    // full is now 36 bytes: header + complete fmt chunk, no data chunk.
    all_fail := true;

    for len: 12..19 { // cut inside the fmt chunk
        s: string;
        s.data = full.data;
        s.count = len;
        _, _, ok := get_wav_header(s);

        print("len %: success=% (want false)\n", len, ok);
        if ok all_fail = false;
    }

    for len: 36..36 {
        s: string;
        s.data = full.data;
        s.count = len;
        _, _, ok := get_wav_header(s);

        print("len %: success=% (want false)\n", len, ok);
        if ok all_fail = false;
    }

    // fmt chunk followed by a partial data chunk header (37..43 bytes)
    tag(*full, "data");
    put32(*full, 0); // 44 bytes

    for len: 37..43 {
        s: string;
        s.data = full.data;
        s.count = len;
        _, _, ok := get_wav_header(s);

        print("len %: success=% (want false)\n", len, ok);
        if ok all_fail = false;
    }

    assert(all_fail);
    print("ok\n");
}
