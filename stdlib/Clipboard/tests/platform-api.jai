// test: skip_on(.ANDROID, .IOS, .WASM, reason = "Clipboard supports only macOS, Windows and Linux/X11") serial
#import "Basic";
#import "Clipboard";

main :: () {
    get: #type () -> string = os_clipboard_get_text;
    text: #type (text: string) = os_clipboard_set_text;
    bitmap: #type (width: s32, height: s32, pixels: *u8, channels: s32, flip: bool) = os_clipboard_set_bitmap;

    assert(get != null && text != null && bitmap != null);
}

// Cites: [@breush/lava-jai, modules/Crater/dwm.jai:101], [@davidcolson/photon, source/main.jai:1390], [@kevinw/jai-shooter, src/main.jai:1140]
//= stdout
//= stderr
