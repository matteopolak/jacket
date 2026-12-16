#scope_module
// Text composition on X11 goes through the input method (XIM) that Xlib opens. A window with text input on gets an
// input context. When the input method can call the program back, it reports the text being composed (the preedit) and
// this file turns that into the same composition events the macOS and Windows paths send. When it cannot, only the
// finished text is reported, so dead keys and compose sequences still work. Either way a key that makes text becomes a
// committed event, and Input does not see it as a key press, as on the other systems.
//
// Xlib needs the process to have chosen its locale to know how to decode text, so the first use calls
// `setlocale(LC_CTYPE, "")`, which reads the usual LC_* and LANG variables.
Posix_Text :: #import "internal/bindings/posix/text";

Text_Context :: struct {
    window: X11.Window;
    ic: X11.XIC;
    enabled: bool;
    focused: bool;
    preedit: [..] u32; // the text being composed, as code points
    caret: int; // in code points
    start: X11.XIMCallback;
    draw: X11.XIMCallback;
    done: X11.XIMCallback;
    caret_moved: X11.XIMCallback;
    destroyed: X11.XIMCallback;
}

// Contexts are allocated one by one: the input method keeps pointers to their callback records.
text_contexts: [..] *Text_Context;

input_method: X11.XIM;
input_method_opened: bool;
input_method_destroyed: X11.XIMCallback;

// Whether text composition is on for a window.
text_input_active :: (window: WT.Window_Type) -> bool {
    for text_contexts if it.window == window return it.enabled;
    return false;
}

// Opens the input method once. Null means this machine has none.
open_input_method :: () -> X11.XIM {
    if input_method_opened return input_method;

    input_method_opened = true;
    display := Connection.get_display();
    if !display return null;

    Posix_Text.setlocale(Posix_Text.LC_CTYPE, "");
    if X11.XSupportsLocale() == 0 return null;

    X11.XSetLocaleModifiers("");
    input_method = X11.XOpenIM(display, null, null, null);
    if !input_method return null;

    input_method_destroyed = .{ null, cast(X11.XIMProc) input_method_gone };
    X11.XSetIMValues(input_method, X11.XNDestroyCallback.data, *input_method_destroyed, cast(*void) null);

    return input_method;
}

// The best way of composing the input method offers: call-backs, or finished text only.
choose_style :: (method: X11.XIM) -> X11.XIMStyle, bool {
    styles: *X11.XIMStyles;

    if X11.XGetIMValues(method, X11.XNQueryInputStyle.data, *styles, cast(*void) null) != null || !styles return 0, false;

    defer X11.XFree(styles);

    wanted := X11.XIMStyle.[
        X11.XIMPreeditCallbacks | X11.XIMStatusNothing,
        X11.XIMPreeditCallbacks | X11.XIMStatusNone,
        X11.XIMPreeditNothing | X11.XIMStatusNothing,
        X11.XIMPreeditNone | X11.XIMStatusNone,
    ];

    for style: wanted for 0..cast(int) styles.count_styles - 1 if styles.supported_styles[it] == style return style, true;

    return 0, false;
}

find_text_context :: (window: X11.Window) -> *Text_Context {
    for text_contexts if it.window == window return it;
    return null;
}

make_text_context :: (window: X11.Window) -> *Text_Context {
    method := open_input_method();
    if !method return null;

    style, found := choose_style(method);
    if !found return null;

    result := New(Text_Context);

    result.window = window;
    result.start = .{ cast(X11.XPointer) result, cast(X11.XIMProc) preedit_start };
    result.draw = .{ cast(X11.XPointer) result, cast(X11.XIMProc) preedit_draw };
    result.done = .{ cast(X11.XPointer) result, cast(X11.XIMProc) preedit_done };
    result.caret_moved = .{ cast(X11.XPointer) result, cast(X11.XIMProc) preedit_caret };
    result.destroyed = .{ cast(X11.XPointer) result, cast(X11.XIMProc) context_gone };

    if (style & X11.XIMPreeditCallbacks) != 0 {
        callbacks := X11.XVaCreateNestedList(0, X11.XNPreeditStartCallback.data, *result.start, X11.XNPreeditDrawCallback.data, *result.draw, X11.XNPreeditDoneCallback.data, *result.done, X11.XNPreeditCaretCallback.data, *result.caret_moved, cast(*void) null);

        result.ic = X11.XCreateIC(method, X11.XNInputStyle.data, style, X11.XNClientWindow.data, window, X11.XNFocusWindow.data, window, X11.XNPreeditAttributes.data, callbacks, X11.XNDestroyCallback.data, *result.destroyed, cast(*void) null);
        X11.XFree(callbacks);
    } else {
        result.ic = X11.XCreateIC(method, X11.XNInputStyle.data, style, X11.XNClientWindow.data, window, X11.XNFocusWindow.data, window, X11.XNDestroyCallback.data, *result.destroyed, cast(*void) null);
    }

    if !result.ic {
        free(result);
        return null;
    }

    add_default(*text_contexts, result);

    return result;
}

free_text_context_storage :: (found: *Text_Context) {
    array_free(found.preedit);
    found.preedit = type_of(found.preedit).{};
}

// Turns composition on or off for a window and says where the candidate list should go: a caret at (x, y) with this
// height, in window pixels. Without an input method on this machine, nothing changes and text keeps arriving as
// `Input`'s TEXT_INPUT events.
set_text_input_x11 :: (window: X11.Window, enabled: bool, x: float, y: float, height: float) {
    found := find_text_context(window);

    if !found {
        if !enabled return;

        found = make_text_context(window);
        if !found return;
    }

    if !found.ic return;

    if enabled {
        found.enabled = true;
        set_focus(found, true);

        // The spot is only used by input methods that place their own candidate window; the rest ignore it.
        spot := X11.XPoint.{ cast(s16) x, cast(s16) (y + height) };
        list := X11.XVaCreateNestedList(0, X11.XNSpotLocation.data, *spot, cast(*void) null);

        X11.XSetICValues(found.ic, X11.XNPreeditAttributes.data, list, cast(*void) null);
        X11.XFree(list);
    } else {
        if found.enabled cancel_preedit(found);

        found.enabled = false;
        set_focus(found, false);
    }
}

set_focus :: (found: *Text_Context, focused: bool) {
    if !found.ic || found.focused == focused return;

    found.focused = focused;

    if focused X11.XSetICFocus(found.ic);
    else X11.XUnsetICFocus(found.ic);
}

// Ends the preedit the program was shown, discarding what the input method still holds.
cancel_preedit :: (found: *Text_Context) {
    if found.ic {
        pending := X11.Xutf8ResetIC(found.ic);
        if pending X11.XFree(pending);
    }

    clear_preedit(found);
}

clear_preedit :: (found: *Text_Context) {
    if !found.preedit.count return;

    found.preedit.count = 0;
    found.caret = 0;
    queue_composition(found.window, "", false, true);
}

// Called on the window's close, and by `detach_text_input`.
release_text_context :: (window: X11.Window) {
    for text_contexts if it.window == window {
        found := it;

        remove it;

        if found.ic {
            // The destroy callback must not run for a context we are freeing.
            found.destroyed = .{};
            X11.XDestroyIC(found.ic);
        }

        free_text_context_storage(found);
        free(found);
        break;
    }

    if !text_contexts.count {
        array_free(text_contexts);
        text_contexts = type_of(text_contexts).{};
    }
}

// Offers a key press to the input method and turns text it produces into a composition event. Returns true when the key
// is consumed.
filter_text_key :: (key: *X11.XKeyEvent) -> bool {
    found := find_text_context(key.window);
    if !found || !found.enabled || !found.ic return false;

    // A shortcut is not text, and neither is a key with Alt or the logo key held.
    if (key.state & (X11.ControlMask | X11.Mod1Mask | X11.Mod4Mask)) != 0 return false;

    bytes: [128] u8;
    status: s32;
    symbol: X11.KeySym;
    count := X11.Xutf8LookupString(found.ic, key, bytes.data, bytes.count, *symbol, *status);

    if status != X11.XLookupChars && status != X11.XLookupBoth return false;
    if count <= 0 || bytes[0] < 32 || bytes[0] == 127 return false;

    {
        push_allocator(context.default_allocator);
        queue_composition(found.window, copy_string(string.{ count, bytes.data }), true, false);
    }

    return true;
}

// Focus follows the window's, as an input method expects.
focus_text_contexts :: (window: X11.Window, gained: bool) {
    found := find_text_context(window);
    if !found || !found.enabled return;

    set_focus(found, gained);
}

// ---- The input method's callbacks -------------------------------------------------------------------

// The preedit begins. -1 says the length of the text has no limit.
preedit_start :: (method: X11.XIM, client: X11.XPointer, call: X11.XPointer) -> s32 #c_call {
    return -1;
}

// The input method changed part of the preedit: `chg_length` characters from `chg_first` become the new text, and the
// caret moves. A missing text deletes.
preedit_draw :: (method: X11.XIM, client: X11.XPointer, call: X11.XPointer) #c_call {
    push_context,defer_pop;
    found := cast(*Text_Context) client;
    data := cast(*X11.XIMPreeditDrawCallbackStruct) call;
    first := cast(int) data.chg_first;
    removed := cast(int) data.chg_length;

    if first < 0 first = 0;
    if first > found.preedit.count first = found.preedit.count;
    if removed < 0 removed = 0;
    if first + removed > found.preedit.count removed = found.preedit.count - first;

    inserted: [..] u32;

    inserted.allocator = context.default_allocator;

    defer array_free(inserted);

    if data.text read_preedit_text(data.text, *inserted);

    spliced: [..] u32;

    spliced.allocator = context.default_allocator;

    for 0..first - 1 array_add(*spliced, found.preedit[it]);
    for inserted array_add(*spliced, it);
    for first + removed..found.preedit.count - 1 array_add(*spliced, found.preedit[it]);

    array_free(found.preedit);
    found.preedit = spliced;

    found.caret = clamp_caret(found, cast(int) data.caret);
    report_preedit(found);
}

// The preedit is over. The finished text, if any, comes as key events.
preedit_done :: (method: X11.XIM, client: X11.XPointer, call: X11.XPointer) #c_call {
    push_context,defer_pop;
    found := cast(*Text_Context) client;

    clear_preedit(found);
}

// The input method asks to move the caret, or tells the program where it is. Only an absolute move is acted on; for
// the others the position written back is where the caret already is.
preedit_caret :: (method: X11.XIM, client: X11.XPointer, call: X11.XPointer) #c_call {
    push_context,defer_pop;
    found := cast(*Text_Context) client;
    data := cast(*X11.XIMPreeditCaretCallbackStruct) call;

    if data.direction == X11.XIMAbsolutePosition {
        moved := clamp_caret(found, cast(int) data.position);

        if moved != found.caret {
            found.caret = moved;
            report_preedit(found);
        }
    }

    data.position = cast(s32) found.caret;
}

// The input method ended this context, for instance because its server went away.
context_gone :: (method: X11.XIM, client: X11.XPointer, call: X11.XPointer) #c_call {
    push_context,defer_pop;
    found := cast(*Text_Context) client;

    found.ic = null;
    found.focused = false;
    clear_preedit(found);
}

input_method_gone :: (method: X11.XIM, client: X11.XPointer, call: X11.XPointer) #c_call {
    input_method = null;
}

clamp_caret :: (found: *Text_Context, position: int) -> int {
    if position < 0 return 0;
    if position > found.preedit.count return found.preedit.count;

    return position;
}

// Sends the whole preedit as one event, with the caret as a UTF-8 byte offset.
report_preedit :: (found: *Text_Context) {
    if !found.preedit.count {
        queue_composition(found.window, "", false, true);
        return;
    }

    text: [..] u8;

    text.allocator = context.default_allocator;

    cursor := 0;

    for found.preedit {
        if it_index == found.caret cursor = text.count;
        append_utf8(*text, it);
    }

    if found.caret >= found.preedit.count cursor = text.count;

    queue_composition(found.window, string.{ text.count, text.data }, false, false, cursor);
}

append_utf8 :: (text: *[..] u8, point: u32) {
    if point < 0x80 {
        array_add(text, cast(u8) point);
    } else if point < 0x800 {
        array_add(text, cast(u8) (0xC0 | (point >> 6)));
        array_add(text, cast(u8) (0x80 | (point & 0x3F)));
    } else if point < 0x10000 {
        array_add(text, cast(u8) (0xE0 | (point >> 12)));
        array_add(text, cast(u8) (0x80 | ((point >> 6) & 0x3F)));
        array_add(text, cast(u8) (0x80 | (point & 0x3F)));
    } else {
        array_add(text, cast(u8) (0xF0 | (point >> 18)));
        array_add(text, cast(u8) (0x80 | ((point >> 12) & 0x3F)));
        array_add(text, cast(u8) (0x80 | ((point >> 6) & 0x3F)));
        array_add(text, cast(u8) (0x80 | (point & 0x3F)));
    }
}

// Reads the code points of an `XIMText`: wide characters are UTF-32 on Linux, and multi-byte text is in the locale's
// encoding, which `mbrtowc` decodes.
read_preedit_text :: (text: *X11.XIMText, out: *[..] u32) {
    if text.encoding_is_wchar != 0 {
        for 0..cast(int) text.length - 1 array_add(out, cast(u32) text._string.wide_char[it]);
        return;
    }

    bytes := text._string.multi_byte;
    if !bytes return;

    state: Posix_Text.mbstate_t;
    offset := 0;

    for 0..cast(int) text.length - 1 {
        point: s32;
        used := Posix_Text.mbrtowc(*point, bytes + offset, 8, *state);

        // 0 is the end of the string; -1 and -2 (as unsigned) are a bad or cut-short sequence.
        if used == 0 || used > 8 break;

        array_add(out, cast(u32) point);
        offset += cast(int) used;
    }
}
