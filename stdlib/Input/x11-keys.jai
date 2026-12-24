// Maps an X11 key symbol to a `Key_Code`.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 3:13:27], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:56:37], [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 4:29:33]
get_key_code :: (key: KeySym) -> Key_Code {
    if key >= XK_F1 && key <= XK_F24 return cast(Key_Code) (cast(u32) Key_Code.F1 + cast(u32) (key - XK_F1));
    if key >= #char "a" && key <= #char "z" return cast(Key_Code) (key - #char "a" + #char "A");
    if key >= #char " " && key <= #char "~" return cast(Key_Code) key;
    if key >= XK_KP_0 && key <= XK_KP_9 return cast(Key_Code) (cast(u64) #char "0" + (key - XK_KP_0));
    for mapping: x11_keys if mapping.native == key return mapping.code;

    return .UNKNOWN;
}

#scope_module
#import "X11";

X11_Key :: struct {
    native: KeySym;
    code: Key_Code;
}

x11_keys := X11_Key.[
    .{ XK_BackSpace, .BACKSPACE }, .{ XK_Tab, .TAB }, .{ XK_Linefeed, .LINEFEED },
    .{ XK_Return, .ENTER }, .{ XK_Escape, .ESCAPE }, .{ XK_Delete, .DELETE },
    .{ XK_Up, .ARROW_UP }, .{ XK_Down, .ARROW_DOWN }, .{ XK_Left, .ARROW_LEFT },
    .{ XK_Right, .ARROW_RIGHT }, .{ XK_Page_Up, .PAGE_UP }, .{ XK_Page_Down, .PAGE_DOWN },
    .{ XK_Home, .HOME }, .{ XK_End, .END }, .{ XK_Insert, .INSERT },
    .{ XK_Pause, .PAUSE }, .{ XK_Scroll_Lock, .SCROLL_LOCK }, .{ XK_Print, .PRINT_SCREEN },
    .{ XK_Alt_L, .ALT }, .{ XK_Alt_R, .ALT }, .{ XK_Control_L, .CTRL },
    .{ XK_Control_R, .CTRL }, .{ XK_Shift_L, .SHIFT }, .{ XK_Shift_R, .SHIFT },
    .{ XK_Super_L, .CMD }, .{ XK_Super_R, .CMD }, .{ XK_Meta_L, .CMD }, .{ XK_Meta_R, .CMD },

    // The keypad: with Num Lock off its digits are the navigation keys.
    .{ XK_KP_Enter, .ENTER }, .{ XK_KP_Tab, .TAB }, .{ XK_KP_Space, .SPACEBAR },
    .{ XK_KP_Add, cast(Key_Code) #char "+" }, .{ XK_KP_Subtract, cast(Key_Code) #char "-" },
    .{ XK_KP_Multiply, cast(Key_Code) #char "*" }, .{ XK_KP_Divide, cast(Key_Code) #char "/" },
    .{ XK_KP_Decimal, cast(Key_Code) #char "." }, .{ XK_KP_Separator, cast(Key_Code) #char "," },
    .{ XK_KP_Equal, cast(Key_Code) #char "=" }, .{ XK_KP_Delete, .DELETE }, .{ XK_KP_Insert, .INSERT },
    .{ XK_KP_Up, .ARROW_UP }, .{ XK_KP_Down, .ARROW_DOWN }, .{ XK_KP_Left, .ARROW_LEFT },
    .{ XK_KP_Right, .ARROW_RIGHT }, .{ XK_KP_Page_Up, .PAGE_UP }, .{ XK_KP_Page_Down, .PAGE_DOWN },
    .{ XK_KP_Home, .HOME }, .{ XK_KP_End, .END }
];
