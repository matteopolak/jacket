// test: only(.LINUX,.MACOS,.WINDOWS)
// ImGui's vectors are Math's: `ImVec2` is `Vector2` and `ImVec4` is `Vector4`, so the values the API returns take
// Math's operators. A member of `IO` named as its own type is written with a `_` after its name.
#import "Basic";
#import "Math";
#import "ImGui";

main :: () {
    #assert(ImVec2 == Vector2);
    #assert(ImVec4 == Vector4);

    ctx := CreateContext();

    io := GetIO();
    io.DisplaySize = .{ 800, 600 };
    io.DeltaTime = 1.0 / 60.0;
    io.IniFilename = null;
    io.ConfigFlags_ |= .NavEnableKeyboard;
    assert(io.ConfigFlags_ & .NavEnableKeyboard != 0);
    assert(io.DisplaySize * 0.5 == Vector2.{ 400, 300 });

    pixels: *u8;
    width, height: s32;

    io.Fonts.GetTexDataAsRGBA32(io.Fonts, *pixels, *width, *height);
    NewFrame();
    SetNextWindowPos(Vector2.{ 10, 20 }, .Always);
    SetNextWindowSize(Vector2.{ 300, 200 }, .Always);
    Begin("Vectors");
    position := GetWindowPos();

    assert(position == Vector2.{ 10, 20 });
    PushStyleColor(.Text, Vector4.{ 1, 0, 0, 1 });
    Text("% + % = %", 1, 2, 3);
    PopStyleColor();
    End();
    Render();
    DestroyContext(ctx);
    print("ok\n");
}

// Ours: ImGui binding generated from the pinned header
//= exit 0
