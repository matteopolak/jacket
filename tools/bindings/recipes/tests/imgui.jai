// Run by tools/bindings/recipe_tests.py for each tested version of the `imgui` recipe.
// Lays out a window with no renderer and clicks its button with injected mouse events.

#import "Basic";
#import "Extensions/Bindings/ImGui";

// One frame of the window. Returns whether the button was clicked, and its center.
frame :: () -> bool, ImVec2 {
    NewFrame();
    SetNextWindowPos(ImVec2.{ 20, 30 }, .Always);
    SetNextWindowSize(ImVec2.{ 320, 180 }, .Always);

    clicked := false;
    center: ImVec2;

    if Begin("Test window") {
        clicked = Button("Press");
        low, high := GetItemRectMin(), GetItemRectMax();
        center = .{ (low.x + high.x) / 2, (low.y + high.y) / 2 };
        Text("% of %", 1, 2);
    }

    End();
    Render();

    return clicked, center;
}

main :: () {
    print("version %\n", to_string(GetVersion()));
    assert(to_string(GetVersion()) == IMGUI_VERSION);
    assert(DebugCheckVersionAndDataLayout(IMGUI_VERSION, size_of(IO), size_of(Style), size_of(ImVec2), size_of(ImVec4),
        size_of(ImDrawVert), size_of(ImDrawIdx)));

    ui := CreateContext();
    io := GetIO();
    io.DisplaySize = .{ 800, 600 };
    io.DeltaTime = 1.0 / 60;
    io.IniFilename = null;

    pixels: *u8;
    width, height: s32;

    io.Fonts.GetTexDataAsRGBA32(io.Fonts, *pixels, *width, *height);
    assert(pixels != null && width > 0 && height > 0);

    clicked, center := frame();
    data := GetDrawData();

    assert(!clicked && data.Valid && data.TotalVtxCount > 0);

    io.AddMousePosEvent(io, center.x, center.y);
    frame();
    io.AddMouseButtonEvent(io, 0, true);
    frame();
    io.AddMouseButtonEvent(io, 0, false);
    clicked = frame();

    assert(clicked, "the button was not clicked");
    DestroyContext(ui);
    print("ok\n");
}
