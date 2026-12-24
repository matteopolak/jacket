// Paths given on the command line are relative to the folder the game was started in.
#import "Basic";
#import "Extensions/Testing";
#load "../game/main.jai";

a_relative_pack_is_found_in_the_current_directory :: (t: *Test) {
    require(set_working_directory(temp_dir(t)));
    // A zip with no entries.
    require(write_entire_file("assets.zip", "PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0"));
    assets: Assets;

    defer assets_close(*assets);
    expect(open_assets(*assets, .{ pack = "assets.zip" }), "the pack opens");
    // A relative --save lands here too.
    expect(file_exists("assets.zip"), "the current directory is unchanged");
} @test

// A window of another shape shows the whole world, centred, as large as it fits.
a_resized_window_shows_the_whole_world :: (t: *Test) {
    renderer: Renderer;

    renderer_fit(*renderer, VIEW_W * 4, VIEW_H * 2);
    expect_equal(renderer.scale, 2.0);
    expect_equal(renderer.offset.x, cast(float) VIEW_W);
    expect_equal(renderer.offset.y, 0.0);
} @test
