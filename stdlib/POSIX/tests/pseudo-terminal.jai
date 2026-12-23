// test: only(.LINUX,.MACOS)
// `openpty` opens both ends of a terminal: what one end writes, the other reads.
#import "Basic";
#import "POSIX";

main :: () {
    controller, terminal: s32;

    assert(openpty(*controller, *terminal, null, null, null) == 0, "a terminal opens");
    assert(isatty(terminal) == 1, "the second end is a terminal");
    assert(write(terminal, "hello".data, 5) == 5, "the program writes to its terminal");

    text: [5] u8;

    assert(read(controller, text.data, text.count) == 5, "the other end reads it");
    print("%\n", cast(string) text);
    close(terminal);
    close(controller);
}

// Ours: a round trip through the C library
//= stdout
//| hello
