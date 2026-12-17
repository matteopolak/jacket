// test: skip_on(.WASM, reason = "the server and client are not built for wasm")
// `download` saves a body to a file, and reports a bad status, a body over the limit and an unwritable file as errors.
#load "support/server_support.jai";
Files :: #import "Extensions/File";

hello :: () -> string {
    return "hello, download";
}

main :: () {
    app: App;

    defer free(*app);
    get(*app, "/hello", hello);

    folder := Files.make_temp_dir("jai-test-download-");

    defer Files.remove_temp_dir(*folder);

    path := Files.join(folder.path, "hello.txt");
    api := test_client(*app);

    defer free(api);

    error := download("/hello", path, api);

    check(error.kind == .NONE, "a 200 body is saved");

    text, failure := Files.read_text(path);

    defer free(text);
    check(!Files.failed(failure) && text == "hello, download", "the file holds the body");

    // Saving again replaces the file.
    check(download("/hello", path, api).kind == .NONE, "a second download replaces the first");

    missing_path := Files.join(folder.path, "missing.txt");

    error = download("/missing", missing_path, api);
    check(error.kind == .STATUS && error.status == 404, "a 404 is a STATUS error");
    check(!Files.exists(missing_path), "a failed status writes no file");

    error = download("/hello", Files.join(folder.path, "small.txt"), api, max_size = 4);
    check(error.kind == .TOO_LARGE, "a body over max_size is TOO_LARGE");

    error = download("/hello", Files.join(folder.path, "no-such-folder", "x.txt"), api);
    check(error.kind == .FILE, "an unwritable path is a FILE error");

    finish();
}

//= stdout
//| ok
