// What the X11 helpers, window creation, input and the GL and WebGPU back ends share about the program's connection to the X server.
#if OS == .LINUX {
    #import "X11";

    // The text and pixels that the program offers on the clipboard.
    Clipboard_Offer :: struct {
        text: string;

        pixels: *u8;
        width: s32;
        height: s32;
        pitch: s32;
    }

    // The atoms looked up once per connection.
    Core_Atoms :: struct {
        protocols: Atom;
        delete_window: Atom;
        demands_attention: Atom;
        wm_state: Atom;
        fullscreen: Atom;

        clipboard: Atom;
        utf8: Atom;
        targets: Atom;
        multiple: Atom;
        atom: Atom;
        png: Atom;
        bmp: Atom;
        jpeg: Atom;

        // An atom no message uses, for requests that need a property name to write to.
        unrelated: Atom;
    }

    // The drag and drop atoms: the property and message names, and the three actions.
    Dnd_Atoms :: struct {
        aware: Atom;
        enter: Atom;
        position: Atom;
        status: Atom;
        type_list: Atom;
        drop: Atom;
        leave: Atom;
        finished: Atom;
        selection: Atom;
        proxy: Atom;

        copy: Atom;
        move: Atom;
        link: Atom;
    }

    Drag_Phase :: enum {
        DROP_IDLE :: 0;
        DROP_CONVERTING :: 1;
        DROP_ENTERED :: 2;
    }

    // One drag that is over a window of the program.
    Drag_State :: struct {
        stage := Drag_Phase.DROP_IDLE;

        protocol_version := 0;
        offered_types: [..] Atom;
        source_window: Window;

        wants_position := false;
        accepts := false;

        rectangle: XRectangle;
        target_window: Window;
        target_toplevel: Window;
        root_window: Window;
        agreed_action: Atom;
        wanted_type: Atom;
        x: s32;
        y: s32;
        time: Time;
    }

    // The data of the latest drop, and what the program accepts.
    Drop_State :: struct {
        data: [..] u8;
        x: int;
        y: int;

        reply_type: Atom;
        reply_action: Atom;

        accepted_types: [..] Atom;
        accepted_actions: [..] Atom;
    }

    // The state of the program's connection to the X server.
    Session_State :: struct {
        display: *Display;

        input_method: XIM;
        input_context: XIC;
        blank_cursor: Cursor;

        atoms: Core_Atoms;
        dnd: Dnd_Atoms;

        clipboard: Clipboard_Offer;
        windows: [..] Window;
        drag: Drag_State;
        drop: Drop_State;
    }

    // The one connection the program shares.
    session: Session_State;

    // Returns whether `win` is one of the windows this process created on the shared display.
    //
    // Returns false for any `display` other than the shared one.
    window_is_ours :: (display: *Display, win: Window) -> bool {
        if display != session.display return false;
        for window: session.windows if window == win return true;
        return false;
    }
}
