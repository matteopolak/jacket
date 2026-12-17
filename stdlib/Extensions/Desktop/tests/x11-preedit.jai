// test: only(.LINUX)
// The input-method callbacks, driven directly with the structures Xlib hands them.
#load "../module.jai";
X :: #import "X11";

wide :: (text: [] s32) -> X.XIMText {
    result: X.XIMText;

    result.length = cast(u16) text.count;
    result.encoding_is_wchar = 1;
    // `wchar_t` is signed on x86-64 and unsigned on arm64 Linux: the binding says which.
    result._string.wide_char = cast(type_of(result._string.wide_char)) text.data;

    return result;
}

main :: () {
    begin_desktop_events();

    found: Text_Context;

    found.window = 5;
    found.enabled = true;

    defer free_text_context_storage(*found);

    kana := s32.[0x304B, 0x306A]; // かな
    text := wide(kana);
    draw := X.XIMPreeditDrawCallbackStruct.{ caret = 2, chg_first = 0, chg_length = 0, text = *text };

    assert(preedit_start(null, cast(X.XPointer) *found, null) == -1, "no limit on the preedit length");
    preedit_draw(null, cast(X.XPointer) *found, cast(X.XPointer) *draw);
    assert(composition_events.count == 1);
    assert(composition_events[0].text == "かな" && composition_events[0].cursor == 6);
    assert(!composition_events[0].commit && !composition_events[0].cancel && composition_events[0].window == 5);

    // Replace the second character, and the caret moves to the front.
    x := s32.[0x78];

    text = wide(x);
    draw = .{ caret = 0, chg_first = 1, chg_length = 1, text = *text };
    preedit_draw(null, cast(X.XPointer) *found, cast(X.XPointer) *draw);
    assert(composition_events.count == 2 && composition_events[1].text == "かx" && composition_events[1].cursor == 0);

    // An emoji takes four bytes, and the caret counts characters.
    emoji := s32.[0x1F600];

    text = wide(emoji);
    draw = .{ caret = 3, chg_first = 2, chg_length = 0, text = *text };
    preedit_draw(null, cast(X.XPointer) *found, cast(X.XPointer) *draw);
    assert(composition_events[2].text == "かx😀" && composition_events[2].cursor == 8);

    // The input method moves the caret without changing the text.
    caret := X.XIMPreeditCaretCallbackStruct.{ position = 1, direction = X.XIMAbsolutePosition };

    preedit_caret(null, cast(X.XPointer) *found, cast(X.XPointer) *caret);
    assert(composition_events.count == 4 && composition_events[3].text == "かx😀" && composition_events[3].cursor == 3);
    assert(caret.position == 1);

    // A multi-byte string arrives in the locale's encoding.
    bytes := "ab\0";
    mb: X.XIMText;

    mb.length = 2;
    mb._string.multi_byte = bytes.data;
    draw = .{ caret = 2, chg_first = 0, chg_length = 4, text = *mb };
    preedit_draw(null, cast(X.XPointer) *found, cast(X.XPointer) *draw);
    assert(composition_events[4].text == "ab" && composition_events[4].cursor == 2);

    // Deleting everything cancels, and so does the end of the preedit when something is left.
    draw = .{ caret = 0, chg_first = 0, chg_length = 2, text = null };
    preedit_draw(null, cast(X.XPointer) *found, cast(X.XPointer) *draw);
    assert(composition_events.count == 6 && composition_events[5].cancel && composition_events[5].text == "");

    text = wide(kana);
    draw = .{ caret = 2, chg_first = 0, chg_length = 0, text = *text };
    preedit_draw(null, cast(X.XPointer) *found, cast(X.XPointer) *draw);
    preedit_done(null, cast(X.XPointer) *found, null);
    assert(composition_events.count == 8 && composition_events[7].cancel);
    preedit_done(null, cast(X.XPointer) *found, null);
    assert(composition_events.count == 8, "an ended preedit ends once");

    // Text is owned and freed on the next pump.
    begin_desktop_events();
    assert(composition_events.count == 0);
    pumping_events = false;
}

//= exit 0
