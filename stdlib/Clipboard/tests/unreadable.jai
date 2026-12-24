// test: only(.LINUX) needs(.DISPLAY) serial
#import "Basic";
#import "Clipboard";
P :: #import "POSIX";

main :: () {
    // Another program's clipboard need not hold text. An image stands for that.
    assert(P.system("printf png | xclip -selection clipboard -t image/png >/dev/null 2>&1") == 0, "xclip is not installed: bash tools/ci/install_ci_native_linux.sh");

    text := os_clipboard_get_text();

    print("% bytes\n", text.count);
    free(text);
}

// Ours: unreadable clipboard data must not abort a program
//= stdout
//| 0 bytes
//= stderr
//| X11 clipboard text retrieval failed
