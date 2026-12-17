// test: only(.LINUX,.MACOS,.WINDOWS)
// The calls that take a C format string also take a Jai format string and its arguments: the text they
// lay out is the text `print` writes, and a `%` it holds is shown as written. `ImGuiContext` names the
// context type.
#import "Basic";
#import "ImGui";

// The size of the last item next to the size of `expected` laid out as it is.
same_size :: (expected: string) -> bool {
    size := GetItemRectSize();
    want := CalcTextSize(temp_c_string(expected));

    return size.x == want.x && size.y == want.y;
}

main :: () {
    ctx: *ImGuiContext = CreateContext();

    io := GetIO();
    io.DisplaySize = ImVec2.{ 800, 600 };
    io.DeltaTime = 1.0 / 60.0;
    io.IniFilename = null;

    pixels: *u8;
    width, height: s32;

    io.Fonts.GetTexDataAsRGBA32(io.Fonts, *pixels, *width, *height);
    NewFrame();
    SetNextWindowSize(ImVec2.{ 600, 400 }, .Always);
    Begin("Formatted");

    label := "frames";

    Text(label);
    assert(same_size("frames"));
    Text("% ms (% FPS)", 16, 60);
    assert(same_size("16 ms (60 FPS)"));
    TextColored(ImVec4.{ 1, 0, 0, 1 }, "% left", 3);
    assert(same_size("3 left"));
    TextDisabled("100\% done, %", "ok");
    assert(same_size("100% done, ok"));
    BulletText("item %", 1);
    SetTooltip("% %", "a", 2);

    if TreeNode("node", "node %", 4) TreePop();

    raw: *u8 = "raw %s";

    TextUnformatted(raw);
    assert(same_size("raw %s"));
    End();
    Render();
    assert(GetDrawData().TotalVtxCount > 0);
    DestroyContext(ctx);
    print("ok\n");
}

// Cites: [@qiekn/mewlife, modules/imgui_sgpu/ui.jai:10]
//= exit 0
