// test: only(.WINDOWS)
// Ours: text input joins the two halves of a character beyond the first 65536 and leaves out DEL
#assert OS == .WINDOWS, "native Windows text requires Windows";

#import "Basic";
I :: #import "Input";
W :: #import "Windows";

main :: () {
    I.input_per_frame_event_and_flag_update();

    // An emoji (U+1F600) in two halves, DEL as Ctrl+Backspace sends it, and a letter.
    for unit: u64.[0xD83D, 0xDE00, 0x7F, 0x61] I.MyWindowProc(null, cast(u32) W.WM_CHAR, unit, 0);

    text: [..] u32;

    for I.events_this_frame if it.type == .TEXT_INPUT array_add(*text, it.utf32);

    assert(text.count == 2 && text[0] == 0x1F600 && text[1] == 0x61, "text input was %", text);
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
