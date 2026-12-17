#import "Basic";

// Loads the macOS file and names the Windows one in the branch the build does not select.
#load "macos/window.jai";

#if false {
    #load "windows/window.jai";
}

main :: () {
    set_title(1, "x");
}
