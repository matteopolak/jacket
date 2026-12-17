// test: skip_on(.WASM, reason = "needs Window_Creation, which has no wasm target")
#import "Basic";
W :: #import "Window_Creation";
#if OS == .WINDOWS Styles :: #import "internal/window/win32-styles";

main :: () {
    #if OS == .WINDOWS {
        #assert size_of(W.Saved_Window_Info) == 24;
        #assert offset_of(W.Saved_Window_Info.style) == 16;
        #assert offset_of(W.Saved_Window_Info.ex_style) == 20;
        #assert Styles.NORMAL_STYLE == 0x00cf0000;
        #assert Styles.FULL_SCREEN_STYLE == 0x90000000;
    } else #if OS == .LINUX {
        #assert size_of(W.Saved_Window_Info) == 0;
    }

    print("ok\n");
}

// Cites: [@jdiaz97/bombjai, src/core/types.jai:235]
//= exit 0
