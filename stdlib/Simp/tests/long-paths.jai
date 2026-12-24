// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// Simp.bitmap_save and bitmap_load on a path longer than the 260 characters Windows allows without
// the `\\?\` prefix, with a name outside ASCII.

// Ours: Simp's image files
#import "Basic";
Fs :: #import "Extensions/File";
S :: #import "Simp";

main :: () {
    folder, made := Fs.make_temp_dir("jai-simp-long-path-");

    assert(!Fs.failed(made), "%", Fs.describe(made));
    defer Fs.remove_temp_dir(*folder);

    segment: [90] u8;

    for *segment it.* = #char "d";

    name := cast(string) segment;
    deep := tprint("%/%/%/%", folder.path, name, name, name);

    assert(deep.count > 260);

    created := Fs.make_dir(deep, parents = true);

    assert(!Fs.failed(created), "%", Fs.describe(created));

    bitmap: S.Bitmap;

    S.bitmap_alloc(*bitmap, 3, 2, .RGBA8);
    defer S.deinit(*bitmap);

    for *bitmap.data it.* = cast(u8) (it_index * 9 + 3);

    for extension: string.["png", "bmp", "tga", "jpg"] {
        path := tprint("%/caf\xC3\xA9.%", deep, extension);

        assert(S.bitmap_save(*bitmap, path, true), "saving %", extension);

        decoded: S.Bitmap;

        assert(S.bitmap_load(*decoded, path), "loading %", extension);
        assert(decoded.width == 3 && decoded.height == 2, "size of %", extension);

        if extension == "png" for byte, i: bitmap.data assert(decoded.data[i] == byte);

        S.deinit(*decoded);
    }

    assert(!S.bitmap_load(*bitmap, tprint("%/missing.png", deep)));
    print("ok\n");
}

//= exit 0
//= stdout
//| ok
