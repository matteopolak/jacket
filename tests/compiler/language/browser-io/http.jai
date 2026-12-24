// The client of Extensions/Http in the browser, through `fetch`. The arguments pick what to do and
// name the server to ask.
#import "Basic";
#import "Extensions/Http";
#import "String";

Note :: struct {
    name: string;
    size: int;
}

Echo :: struct {
    method: string;
    body: string;
    content_type: string;
    token: string;
    cookie: string;
}

report :: (what: string, error: Client_Error) {
    print("% %", what, error.kind);
    if error.kind == .UNSUPPORTED print(" (%)", error.message);

    print("\n");
}

echo :: (what: string, response: Client_Response, error: Client_Error) {
    if error.kind != .NONE {
        report(what, error);
        return;
    }

    answered := response;

    defer close(*answered);

    seen, failure := read_json(*answered, Echo);

    print("% % % [%] [%] % [%]\n", what, answered.status, seen.method, seen.body, seen.content_type, failure.kind, seen.token);
}

methods :: (api: *Client) {
    set_header(api, "X-Token", "t1");

    response, error := get(api, "/echo");

    echo("get", response, error);

    response, error = post(api, "/echo", Note.{ "a", 2 });
    echo("post", response, error);

    response, error = put(api, "/echo", Note.{ "b", 3 });
    echo("put", response, error);

    response, error = patch(api, "/echo", Note.{ "c", 4 });
    echo("patch", response, error);

    response, error = delete(api, "/echo");
    echo("delete", response, error);

    response, error = send(api, .{ method = .POST, url = "/echo", body = bytes_of("raw"), headers = Header_Field.[.{ name = "Content-Type", value = "text/plain" }] });
    echo("send", response, error);

    response, error = head(api, "/echo");
    print("head % %\n", error.kind, response.status);

    type, found := header(*response, "content-type");

    print("header % %\n", found, type);
    close(*response);

    response, error = options(api, "/echo");
    print("options % %\n", error.kind, response.status);
    close(*response);
}

errors :: (api: *Client) {
    note, error := get_json("/note", Note, api);

    print("json % % %\n", error.kind, note.name, note.size);

    text, missing := get_text("/status", api);

    print("status % % % %\n", missing.kind, missing.status, missing.title, missing.message);

    _, wrong := get_json("/text", Note, api);

    print("decode % %\n", wrong.kind, wrong.status);

    response, failure := get(api, "/status");

    print("response % %\n", failure.kind, response.status);
    close(*response);

    _, bad := get(api, "ftp://example.com/x");

    report("url", bad);

    _, nothing := get(api, "http://127.0.0.1:1/");

    report("closed port", nothing);

    _, cors := get(api, "/nocors");

    report("cors", cors);
    print("cors says what to send %\n", contains(cors.message, "Access-Control-Allow-Origin"));
    print("moved ");
    text, failure = get_text("/redirect", api);
    print("% %\n", failure.kind, text);
}

pieces :: (api: *Client) {
    response, error := get(api, "/big");
    buffer: [1000] u8;
    total := 0;
    reads := 0;
    wrong := 0;

    while true {
        count, failure := read_some(*response, buffer);

        if failure.kind != .NONE {
            report("read", failure);
            break;
        }

        if count == 0 break;

        for i: 0..count - 1 {
            if buffer[i] != cast(u8) ((total + i) % 251) wrong += 1;
        }

        total += count;
        reads += 1;
    }

    print("pieces % % % %\n", error.kind, total, reads >= 300, wrong);
    close(*response);

    response, error = get(api, "/big");

    bytes, failure := read_bytes(*response);

    print("whole % %\n", failure.kind, bytes.count);
    array_free(bytes);

    _, twice := read_text(*response);

    report("twice", twice);
    close(*response);

    response, error = send(api, .{ url = "/big", max_response_size = 4096 });
    bytes, failure = read_bytes(*response);
    print("too large %\n", failure.kind);
    close(*response);
}

timeouts :: (api: *Client) {
    _, error := send(api, .{ url = "/slow", timeout = 300 });

    report("slow head", error);

    response, started := send(api, .{ url = "/slowbody", timeout = 1500 });
    _, failure := read_text(*response);

    print("slow body % % %\n", started.kind, response.status, failure.kind);
    close(*response);

    // Closing a response cancels what is left of it.
    response, started = get(api, "/slowbody");
    close(*response);

    note, after := get_json("/note", Note, api);

    print("after % %\n", after.kind, note.name);
}

refused :: (api: *Client) {
    for string.["Cookie", "host", "Sec-Fetch-Mode", "Proxy-Authorization", "User-Agent", "Content-Length"] {
        _, error := send(api, .{ url = "/echo", headers = Header_Field.[.{ name = it, value = "x" }] });

        report(it, error);
    }

    _, body := send(api, .{ url = "/echo", body = bytes_of("x") });

    report("get body", body);

    _, limit := send(api, .{ url = "/echo", max_redirects = 3 });

    report("limit", limit);

    _, manual := send(api, .{ url = "/redirect", max_redirects = 0 });

    report("no redirects", manual);

    quiet: Client;
    quiet.base_url = api.base_url;
    quiet.http2 = false;
    _, version := get(*quiet, "/echo");

    report("http2", version);

    quiet.http2 = true;
    quiet.user_agent = "mine";
    _, agent := get(*quiet, "/echo");

    report("user agent", agent);

    _, upgrade := client_upgrade(api, "http://localhost/", .[]);

    report("upgrade", upgrade);
}

cookies :: (api: *Client) {
    response, error := get(api, "/echo");
    seen, _ := read_json(*response, Echo);

    print("cookie % [%]\n", error.kind, seen.cookie);
    close(*response);
}

main :: () {
    args := get_command_line_arguments();
    api: Client;
    api.base_url = args[2];

    defer free(*api);

    if args[1] == {
        case "methods";
            methods(*api);
        case "errors";
            errors(*api);
        case "pieces";
            pieces(*api);
        case "timeouts";
            timeouts(*api);
        case "refused";
            refused(*api);
        case "cookies";
            cookies(*api);
    }
}

// Ours: the browser target's client of Extensions/Http
