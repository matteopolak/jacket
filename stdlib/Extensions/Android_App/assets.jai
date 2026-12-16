// Reads the asset `name`, a path relative to the app's `assets` folder (`jacket build --target android` packs
// `android/assets` there), and returns its bytes and true; or an empty array and false when the app has no such asset.
// The bytes use `context.allocator`; free them with `array_free`.
//
// ```jai,no_run,only(android)
// #import "Basic";
// Android :: #import "Android"()(DEFINE_ANDROID_MAIN_AND_CALL_THIS = app_main);
// #import "Extensions/Android_App";
//
// // The program needs a `main` to be built as an example; the app starts in `app_main`.
// main :: () {}
//
// app_main :: () {
//     bytes, ok := read_asset("levels/one.txt");
//
//     if ok {
//         defer array_free(bytes);
//         log_write(.INFO, "game", tprint("the level is % bytes", bytes.count));
//     }
//
//     _, found := read_asset("no/such/file");
//     assert(!found);
// }
// ```
read_asset :: (name: string) -> bytes: [] u8, ok: bool {
    app := Android.android_app_state();

    if app.activity == null || app.activity.assetManager == null return .[], false;

    asset := Android.AAssetManager_open(app.activity.assetManager, temp_c_string(name), cast(s32) Android.AASSET_MODE.BUFFER);
    if asset == null return .[], false;
    defer Android.AAsset_close(asset);

    size := Android.AAsset_getLength64(asset);
    if size < 0 return .[], false;

    bytes := NewArray(size, u8, initialize = false);
    done: s64;

    while done < size {
        got := Android.AAsset_read(asset, bytes.data + done, cast(u64) (size - done));

        if got <= 0 {
            array_free(bytes);
            return .[], false;
        }

        done += got;
    }

    return bytes, true;
}
