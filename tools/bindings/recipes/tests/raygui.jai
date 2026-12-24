// Run by tools/bindings/recipe_tests.py for each tested version of the `raygui` recipe. It opens no window, so it
// covers the library's state, styles and icons, and draws no control.

#import "Basic";
#import "Extensions/Bindings/Raylib";
#import "Extensions/Bindings/Raygui";

main :: () {
    print("version %\n", RAYGUI_VERSION);

    // A style property of the defaults reaches every control, and one of a control only that one.
    GuiSetStyle(xx GuiControl.DEFAULT, xx GuiControlProperty.TEXT_PADDING, 7);
    assert(GuiGetStyle(xx GuiControl.BUTTON, xx GuiControlProperty.TEXT_PADDING) == 7);
    GuiSetStyle(xx GuiControl.BUTTON, xx GuiControlProperty.TEXT_PADDING, 3);
    assert(GuiGetStyle(xx GuiControl.BUTTON, xx GuiControlProperty.TEXT_PADDING) == 3);
    assert(GuiGetStyle(xx GuiControl.LABEL, xx GuiControlProperty.TEXT_PADDING) == 7);

    GuiSetState(xx GuiState.STATE_DISABLED);
    assert(GuiGetState() == xx GuiState.STATE_DISABLED);
    GuiSetState(xx GuiState.STATE_NORMAL);

    GuiLock();
    assert(GuiIsLocked());
    GuiUnlock();
    assert(!GuiIsLocked());

    text := to_string(GuiIconText(xx GuiIconName.ICON_FILE_SAVE, "Save"));

    assert(text == tprint("#00%#Save", cast(int) GuiIconName.ICON_FILE_SAVE), text);
    assert(GuiGetIcons() != null);

    print("ok\n");
}
