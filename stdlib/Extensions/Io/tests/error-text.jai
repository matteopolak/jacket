// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Every Io_Error has its own one-line text, and the teardown for a channel and a line reader is the unqualified `free`.
#import "Basic";
#import "Extensions/Io";

main :: () {
    seen: [..] string;

    defer array_free(seen);

    for error: Io_Error.NONE..Io_Error.OTHER {
        text := error_text(error);

        assert(text.count > 0 && text != "unknown error", tprint("%", error));

        for seen assert(it != text, tprint("% repeats a text", error));
        array_add(*seen, text);
    }

    io_run(() {
        channel := make_channel(int, 1);

        free(channel);

        lines := make_line_reader(.{});

        free(*lines);
        assert(lines.buffer.count == 0);
    });

    print("ok\n");
}

//= stdout
//| ok
//= exit 0
