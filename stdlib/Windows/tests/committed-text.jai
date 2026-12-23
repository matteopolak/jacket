// test: only(.WINDOWS)
#import "Basic";
I :: #import "Input";
W :: #import "Windows";

main :: () {
    I.input_per_frame_event_and_flag_update();
    I.MyWindowProc(null, W.WM_CHAR, 31, 0);
    assert(I.events_this_frame.count == 0);
    I.MyWindowProc(null, W.WM_CHAR, 0xd83d, 0);
    I.MyWindowProc(null, W.WM_CHAR, 0xde00, 0);
    // The two halves of U+1F600 are one character.
    assert(I.events_this_frame.count == 1);
    assert(I.events_this_frame[0].utf32 == 0x1f600);
    assert(I.events_this_frame[0].text_input_count == 0);
    print("ok\n");
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0
