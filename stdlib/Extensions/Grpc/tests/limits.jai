// A server that fails a call over a limit of its own answers with the status, not with a reset.
// test: skip_on(.WASM, reason = "native RPC/HTTP scheduler")
#load "../../Http/tests/support/server_support.jai";
Tls :: #import "Extensions/Tls";
G :: #import "Extensions/Grpc";
#load "../../Tls/tests/fixtures/certs.jai";

RECEIVE :: G.Method.{ path = "/fixture.Limits/Receive" };
SEND :: G.Method.{ path = "/fixture.Limits/Send" };

// The request is over the server's max_message.
receive_large :: (call: *G.Call, _data: *void) -> G.Status {
    _, kind := G.receive_bytes(call);

    assert(kind == .ERROR);
    return .{ code = .INTERNAL };
}

// The reply is over the server's max_message.
send_large :: (call: *G.Call, _data: *void) -> G.Status {
    message, kind := G.receive_bytes(call);

    assert(kind == .MESSAGE);
    if message.data free(message.data);

    reply: [17] u8;

    return G.send_bytes(call, reply);
}

handler :: (request: *Request) -> Response {
    options := G.Call_Options.{ max_message = 16 };

    if request.path == RECEIVE.path return G.serve_call(request, RECEIVE, receive_large, null, options);
    return G.serve_call(request, SEND, send_large, null, options);
}

exercise :: (base: string, _server: *Server) {
    config: Tls.Tls_Config;
    config.roots_pem = CA_PEM;
    config.alpn = string.["h2"];
    assert(Tls.tls_config_init(*config).kind == .NONE);
    defer Tls.tls_config_free(*config);
    channel: G.Channel;
    channel.transport.base_url = base;
    channel.transport.tls = *config;
    defer G.close_channel(*channel);

    for method: G.Method.[RECEIVE, SEND] {
        call, opened := G.open_call(*channel, method, .{ deadline_ms = to_milliseconds(current_time_monotonic()) + 5000 });

        assert(opened.code == .OK);
        defer G.close(*call);

        request: [17] u8;
        length := ifx method.path == RECEIVE.path then request.count else 1;
        sent := G.send_bytes(*call, .{ length, request.data });

        assert(sent.code == .OK);
        half := G.close_send(*call);

        G.free_status(*half);

        final := G.finish(*call);

        defer G.free_status(*final);
        assert(final.code == .RESOURCE_EXHAUSTED && final.cause == .NONE, "%: % %", method.path, final.code, final.cause);
    }
}

app: App;

main :: () {
    if !supported() return;

    post(*app, RECEIVE.path, handler);
    post(*app, SEND.path, handler);
    config: Tls.Tls_Config;
    config.certificate_chain_pem = SERVER_PEM;
    config.private_key_pem = SERVER_KEY;
    config.alpn = string.["h2"];
    assert(Tls.tls_config_init(*config).kind == .NONE);
    defer Tls.tls_config_free(*config);
    app.config.tls = *config;
    app.config.write_timeout = 0;
    run_server(*app, exercise);
    finish();
}

//= exit 0
