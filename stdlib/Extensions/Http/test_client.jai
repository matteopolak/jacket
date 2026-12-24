// A client wired to an `App` instead of the network, for end-to-end tests. It is the same
// `Client` as the real one: every call (`get`, `post`, `send`, `read_json`...) works on it and returns
// the same types, and relative URLs (`"/notes/1"`) are what you write.
//
// ```jai,ignore
// app: App;
// get(*app, "/notes/{id}", get_note);
//
// api := test_client(*app);
//
// response := get(api, "/notes/1");
// expect_status(response, 200);
// ```
//
// Each request goes through a connection made of two ends of an in-memory pipe (`Io.make_pipe`):
// the app's real connection loop reads it, so the codec, framing, keep-alive, middleware,
// routing, extractors, error mapping and the response writer all run, only the socket is
// missing. Everything happens on one scheduler thread in an order that depends on nothing but
// the code, so a test gives the same result every time.
//
// Outside `Io.io_run` every call runs a short scheduler of its own (see `send`), so a test needs
// no setup; inside one (a test that spawns fibers, or uses the real client against another
// server) the same calls run on the calling fiber and keep their connections between calls.
// `over_tcp` serves the app on a free loopback port instead, for tests where the network path
// matters.

// How `test_client` reaches the app: in memory (the default) or over a loopback socket, whether redirects are followed, and the
// timeout of a request.
//
// ```jai,skip_on(wasm)
// go_home :: () -> Response {
//     return redirect("/home");
// }
//
// home :: () -> string {
//     return "home";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/", go_home);
//     get(*app, "/home", home);
//
//     plain := test_client(*app);
//     first, _ := get(plain, "/");
//     assert(first.status == 302); // the default hands the redirect back
//     close(*first);
//
//     following := test_client(*app, .{ follow_redirects = true });
//     second, _ := get(following, "/");
//     assert(second.status == 200);
//     close(*second);
// }
// ```
Test_Options :: struct {
    // Serve the app on a loopback socket (a free port, started on first use) instead of in
    // memory. This sets `app.config.address` and turns `handle_signals` off.
    over_tcp := false;

    // Follow redirects like the real client. Off, a 3xx is the response, so it can be checked
    // (`expect_redirect`); `send(api, .{ url = ..., max_redirects = 5 })` follows for one request.
    follow_redirects := false;

    // Milliseconds a request may take before it fails with `.TIMED_OUT` (the client's `timeout`).
    timeout := 10_000;
}

// A client for `app`. The app must stay alive and unchanged in its routes while the client is
// used; its `state` pointer is yours to inspect between requests. The client belongs to the test
// run (`run_tests` frees it afterwards); `free` releases one sooner.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app); // in memory: no socket
//     defer free(api);
//
//     response, error := get(api, "/hello");
//     assert(error.kind == .NONE);
//     defer close(*response);
//
//     assert(response.status == 200);
// }
// ```
test_client :: (app: *App, options := Test_Options.{}) -> *Client {
    target := New(Test_Target);

    target.app = app;
    target.over_tcp = options.over_tcp;

    if options.over_tcp {
        app.config.address = "127.0.0.1:0";
        app.config.handle_signals = false;
    }

    client := New(Client);

    client.timeout = options.timeout;
    client.max_redirects = ifx options.follow_redirects then 10 else 0;
    client.transport.data = target;
    client.transport.base = test_base;
    client.transport.open = test_open;

    // The test that made them releases them when it ends.
    if !test_clients.count {
        test := Testing.current_test();

        if test Testing.cleanup(test, (data: *void) {
            free_test_clients();
        });
    }

    array_add(*test_clients, client);

    return client;
}

// Releases a client: the default headers it holds and, for one made by `test_client`, the client
// itself. `run_tests` frees the clients of a test by itself, so free a test client only when it
// should not live to the end of the test. Free responses first. A test client must not be used
// afterwards; a `Client` you declared yourself is reset and may be used again.
//
// ```jai,skip_on(wasm)
// hello :: () -> string {
//     return "hello";
// }
//
// main :: () {
//     app: App;
//     defer free(*app);
//
//     get(*app, "/hello", hello);
//
//     api := test_client(*app);
//
//     response, _ := get(api, "/hello");
//     assert(response.status == 200);
//     close(*response); // responses first: they must not be used after the client is freed
//
//     free(api);
// }
// ```
free :: (client: *Client) {
    made_by_test_client := false;

    for test_clients {
        if it == client {
            remove it;

            made_by_test_client = true;

            break;
        }
    }

    if made_by_test_client free(client.transport.data);

    // The registry must not keep its buffer alive once the last test client is gone.
    if made_by_test_client && test_clients.count == 0 array_reset(*test_clients);

    for client.headers {
        free(it.name.data);
        free(it.value.data);
    }

    array_reset(*client.headers);

    if made_by_test_client free(cast(*void) client);
    else client.* = .{};
}

#scope_module

Test_Target :: struct {
    app: *App;
    over_tcp: bool;
}

// The server side of one test client on one scheduler: the connections of a memory client, or the
// listener of a TCP one.
Test_Host :: struct {
    target: *Test_Target;
    server: *Server;
}

Test_Hosts :: struct {
    list: [..] *Test_Host;
}

test_hosts_key: s32;

// Every client made by `test_client` and not yet freed.
test_clients: [..] *Client;

free_test_clients :: () {
    while test_clients.count > 0 free(test_clients[test_clients.count - 1]);
}

test_host :: (target: *Test_Target) -> *Test_Host, Io.Io_Error {
    hosts := cast(*Test_Hosts) Io.scheduler_local(*test_hosts_key);

    if !hosts {
        hosts = New(Test_Hosts);

        Io.set_scheduler_local(*test_hosts_key, hosts, drop_test_hosts);
    }

    for hosts.list if it.target == target return it, .NONE;

    host := New(Test_Host);

    host.target = target;

    if target.over_tcp {
        server, error := start(target.app);

        if error.kind != .NONE {
            print("Http: %\n", error_text(error), to_standard_error = true);

            free(host);

            return null, ifx error.kind == .CANNOT_LISTEN then error.io_error else Io.Io_Error.INVALID;
        }

        host.server = server;
    } else {
        invalid := check_app(target.app);

        if invalid.kind != .NONE {
            print("Http: %\n", error_text(invalid), to_standard_error = true);

            free(host);

            return null, .INVALID;
        }

        host.server = New(Server);
        host.server.app = target.app;
    }

    array_add(*hosts.list, host);

    return host, .NONE;
}

// The scheduler is over: its connection fibers have ended, so only the listener is left.
drop_test_hosts :: (value: *void) {
    hosts := cast(*Test_Hosts) value;

    for hosts.list {
        if it.target.over_tcp {
            it.server.stopping = true;

            Io.close(it.server.listener, now = true);
        }

        free(it.server);
        free(it);
    }

    array_reset(*hosts.list);
    free(hosts);
}

test_base :: (data: *void) -> string {
    target := cast(*Test_Target) data;

    if !target.over_tcp return "http://localhost";

    host, error := test_host(target);

    if error != .NONE return "";

    return server_url(host.server);
}

test_open :: (data: *void, url: Url) -> Link, Io.Io_Error {
    target := cast(*Test_Target) data;

    host, error := test_host(target);

    if error != .NONE return .{}, error;

    if target.over_tcp {
        stream, connect_error := Io.connect(host.server.address);

        if connect_error != .NONE return .{}, connect_error;

        return tcp_link(stream), .NONE;
    }

    near, far := Io.make_pipe();

    adopt(host.server, pipe_link(far));

    return pipe_link(near), .NONE;
}
