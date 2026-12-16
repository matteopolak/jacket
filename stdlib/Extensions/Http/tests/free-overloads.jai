// test: skip_on(.WASM, reason = "the server and client are not built for wasm")
// `free` on every Http type that owns memory reaches its own overload, not Basic's `free(*void)`,
// and leaves the value zeroed so a second call is harmless.
#load "support/server_support.jai";

hello :: () -> string {
    return "hello";
}

main :: () {
    app: App;

    get(*app, "/hello", hello);
    free(*app);
    assert(app.groups.count == 0);
    free(*app);

    plain: Client;

    set_header(*plain, "X-One", "1");
    free(*plain);
    assert(plain.headers.count == 0);
    free(*plain);

    parser: Parser;

    init(*parser, .REQUEST);
    free(*parser);
    free(*parser);

    served: App;

    defer free(*served);
    get(*served, "/hello", hello);

    api := test_client(*served);
    response, error := get(api, "/hello");

    assert(error.kind == .NONE && response.status == 200);
    close(*response);
    assert(response.status == 0);
    close(*response);
    free(api);

    upgrade: Client_Upgrade;

    close(*upgrade);
    close(*upgrade);

    text, text_error := get_text("/hello", test_client(*served));

    assert(text_error.kind == .NONE && text == "hello");
    free(text);

    _, missing := get_text("/missing", test_client(*served));

    assert(missing.kind == .STATUS && missing.status == 404);
}

//= exit 0
