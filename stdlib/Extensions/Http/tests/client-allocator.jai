// test: skip_on(.WASM, reason = "needs the Http server and router, which are not built for wasm")
// A caller may read and request under an allocator of its own, temporary storage above all: what
// the client keeps for later requests (pooled connections, HTTP/2 state) must not come from it.
#load "support/server_support.jai";

Tls :: #import "Extensions/Tls";

#load "../../Tls/tests/fixtures/certs.jai";

load :: (name: string) -> string {
    for DATA if it.name == name return it.text;

    assert(false, "no test file %", name);

    return "";
}

// The body arrives after the head, so reading it is what returns the connection to the pool.
late :: () -> Response {
    return stream_response((stream: *Stream, data: *void) {
        Io.sleep(5);
        send_chunk(stream, "hi");
    }, null, "text/plain");
}

// Three requests on one kept connection, everything the caller gets in temporary storage, which
// is reset in between.
requests :: (api: *Client, how: string) {
    for 1..3 {
        response, error := get(api, "/late");
        text, read_error := read_text(*response,, temp);

        check(error.kind == .NONE && read_error.kind == .NONE && text == "hi", "%, request %: % '%'", how, it, response.status, text);
        close(*response);

        all, _ := get(api, "/late",, temp);
        body, _ := read_text(*all,, temp);

        check(body == "hi", "%, wholly temporary request %: % '%'", how, it, all.status, body);
        close(*all,, temp);

        reset_temporary_storage();
    }
}

over_http1 :: (base: string, server: *Server) {
    api: Client;
    api.base_url = copy_string(base);
    defer free(api.base_url);

    requests(*api, "HTTP/1.1");
}

over_h2 :: (base: string, server: *Server) {
    config: Tls.Tls_Config;
    config.roots_pem = load("ca.pem");
    config.alpn = string.["h2", "http/1.1"];
    check(Tls.tls_config_init(*config).kind == .NONE, "client config");
    defer release_tls_config(*config);

    api: Client;
    api.base_url = copy_string(base);
    defer free(api.base_url);
    api.tls = *config;

    requests(*api, "HTTP/2");
}

app: App;
secure: App;

main :: () {
    if !supported() return;

    get(*app, "/late", late);
    get(*secure, "/late", late);

    server_config: Tls.Tls_Config;
    server_config.certificate_chain_pem = load("server.pem");
    server_config.private_key_pem = load("server.key");
    server_config.alpn = string.["h2", "http/1.1"];
    check(Tls.tls_config_init(*server_config).kind == .NONE, "server config");

    secure.config.tls = *server_config;
    defer secure.config.tls = null;

    run_server(*app, over_http1);
    run_server(*secure, over_h2);

    finish();
}

//= exit 0
