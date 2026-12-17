// One platform's file: `windows/window.jai` defines `set_title` with the same parameter names and is named, not
// loaded, by `../main.jai`, so the ignored `title` here is the other's.
set_title :: (window: int, title: string) {
    print("macos %\n", window);
}
