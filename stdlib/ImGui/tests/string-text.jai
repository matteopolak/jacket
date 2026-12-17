// test: only(.LINUX,.MACOS,.WINDOWS)
// The calls that take a text as `text_begin` and `text_end` also take a Jai `string`, which needs no terminator: the draw
// list adds a text, and the sizes of the whole string and of a part of it differ by what the part leaves out.
#import "Basic";
#import "String";
#import "ImGui";

main :: () {
    ctx := CreateContext();
    io := GetIO();

    io.DisplaySize = ImVec2.{ 800, 600 };
    io.DeltaTime = 1.0 / 60.0;
    io.IniFilename = null;

    pixels: *u8;
    width, height: s32;

    io.Fonts.GetTexDataAsRGBA32(io.Fonts, *pixels, *width, *height);
    NewFrame();

    text := "string with a tail that is not drawn";
    part := slice(text, 0, 6);
    whole := CalcTextSize(text);

    assert(whole.x > CalcTextSize(part).x, "a part is narrower than the whole");
    assert(CalcTextSize(part).x == CalcTextSize("string").x, "the bounds are the string's, not a terminator");

    SetNextWindowPos(ImVec2.{ 0, 0 }, .Always);
    SetNextWindowSize(ImVec2.{ 400, 200 }, .Always);

    if Begin("Text") {
        draw_list := GetWindowDrawList();
        before := draw_list.VtxBuffer.Size;

        draw_list.AddText(draw_list, ImVec2.{ 10, 10 }, GetColorU32(.Text), text);
        draw_list.AddText(draw_list, GetFont(), 13, ImVec2.{ 10, 30 }, GetColorU32(.Text), part);

        assert(draw_list.VtxBuffer.Size > before, "the draw list has the vertices of the text");
        TextUnformatted(part);
    }

    End();
    Render();
    DestroyContext(ctx);
}

// Ours: ImGui binding generated from the pinned header
//= exit 0
