// The HTTP/2 server h2spec runs against: HTTPS with ALPN h2 and the test certificate, answering GET and POST on
// any path with a small text body. tools/stdlib/h2spec_conformance.py builds it and runs h2spec in a sandbox.
//
//     jaic tools/stdlib/h2spec/server.jai -exe ./h2_server
//     ./h2_server 127.0.0.1:8443
#import "Basic";
#import "Extensions/Http";
Tls :: #import "Extensions/Tls";

#load "../../../stdlib/Extensions/Tls/tests/fixtures/certs.jai";

load :: (name: string) -> string {
    for DATA if it.name == name return it.text;

    return "";
}

// Answers once the whole request has arrived, as an application that reads its request does. Many of h2spec's
// cases open a stream without ending it and then misbehave; a handler that answered at the request head would
// already have finished the stream by then.
answer :: (body: *Body) -> string, Http_Error {
    bytes, error := read_all(body);

    if error.kind != .NONE return "", error;

    return tprint("received % bytes\n", bytes.count), .{};
}

main :: () {
    app: App;
    tls: Tls.Tls_Config;

    app.config.address = "127.0.0.1:8443";

    args := get_command_line_arguments();

    if args.count > 1 app.config.address = args[1];

    tls.certificate_chain_pem = load("server.pem");
    tls.private_key_pem = load("server.key");
    tls.alpn = string.["h2", "http/1.1"];

    if Tls.tls_config_init(*tls).kind != .NONE {
        print("cannot load the test certificate\n", to_standard_error = true);
        exit(1);
    }

    app.config.tls = *tls;
    app.config.threads = 1;

    get(*app, "/", answer);
    get(*app, "/{rest...}", answer);
    post(*app, "/", answer, max_body = 1024 * 1024);
    post(*app, "/{rest...}", answer, max_body = 1024 * 1024);

    error := serve(*app);

    if error.kind != .NONE {
        print("%\n", error_text(error), to_standard_error = true);
        exit(1);
    }
}
