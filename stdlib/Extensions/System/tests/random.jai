// Ours: the system's secure random generator through Extensions/System.
#import "Basic";
#import "Extensions/System";
#import "Extensions/Testing";

#if OS != .WASM {
    fills_every_request_size :: (t: *Test) {
        // Past one system call's limit on Unix (256 bytes) and across several.
        for size: int.[0, 1, 255, 256, 257, 1000, 100000] {
            bytes := NewArray(size, u8);
            defer array_free(bytes);

            expect(random_bytes(bytes), tprint("size %", size));
        }
    } @test

    does_not_repeat :: (t: *Test) {
        a: [32] u8;
        b: [32] u8;

        expect(random_bytes(a));
        expect(random_bytes(b));
        expect(memcmp(a.data, b.data, 32) != 0, "two 32-byte draws are equal");
        zero: [32] u8;

        expect(memcmp(a.data, zero.data, 32) != 0, "a 32-byte draw is all zero");
    } @test

    covers_the_whole_buffer :: (t: *Test) {
        // A large buffer filled to its end: every 4096-byte page has a nonzero byte.
        bytes := NewArray(65536, u8);

        defer array_free(bytes);

        expect(random_bytes(bytes));

        for page: 0..15 {
            any := false;
            for i: 0..4095 if bytes[page * 4096 + i] != 0 any = true;
            expect(any, tprint("page % is all zero", page));
        }
    } @test
}
