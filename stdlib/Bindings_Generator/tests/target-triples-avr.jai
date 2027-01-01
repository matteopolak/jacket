// test: only(.LINUX,.MACOS)
// 16-bit pointers: AVR packs everything and `size_t` is 2 bytes. Its own test, because clang 18 aligns AVR's `short` to
// 2 and newer clangs to 1, so a run with LLVM 18 leaves this test out.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

#load "targets/generate-layout.jai";

main :: () {
    push_context {
        context.logger = capture;

        avr := generate(.["--target=avr", "-mmcu=atmega328p"]);

        assert(avr != "" && errors.count == 0);
        assert(contains(avr, "count: u16;"));
        assert(contains(avr, "#assert(size_of(Mixed) == 15);"));
        assert(contains(avr, "#assert(offset_of(Mixed, \"pointer\") == 9);"));
        assert(contains(avr, "#assert(size_of(Names) == 16);"));
    }

    print("AVR layout passed\n");
}

// Ours: generator behaviour for a 16-bit target
//= exit 0
