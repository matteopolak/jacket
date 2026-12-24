// test: skip_on(.WASM, reason = "needs the Http server and router, which are not built for wasm")
// Cookies: reading and setting them on the server, the client's jar (RFC 6265), hostile names,
// values and `Set-Cookie` headers, and several `Set-Cookie` headers over HTTP/1.1 and HTTP/2.
// Run from this directory.
#load "support/server_support.jai";

#import "String";

Tls :: #import "Extensions/Tls";

#load "../../Tls/tests/fixtures/certs.jai";

load :: (name: string) -> string {
    for DATA if it.name == name return it.text;

    assert(false, "no test file %", name);

    return "";
}

// ---- Server

login :: () -> Response {
    response := text("welcome");

    ok := set_cookie(*response, "session", "s3cr3t");

    check(ok, "a plain session cookie");

    ok = set_cookie(*response, "theme", "dark", .{ http_only = false, max_age = 3600 });
    check(ok, "a second cookie");

    return response;
}

logout :: () -> Response {
    response := text("bye");

    ok := remove_cookie(*response, "session");
    check(ok, "removing a cookie");

    return response;
}

whoami :: (request: *Request) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for request_cookies(request) print_to_builder(*builder, "[%=%]", it.key, it.value);

    return builder_to_string(*builder,, temp);
}

away :: () -> Response {
    response := redirect("/whoami");

    ok := set_cookie(*response, "seen", "1");
    check(ok, "a cookie on a redirect");

    return response;
}

refusals :: () {
    refused :: (name: string, value: string, options := Cookie_Options.{}, loc := #caller_location) {
        response: Response;

        ok := set_cookie(*response, name, value, options);

        check(!ok && response.headers.count == 0, "line %: '%'='%' was accepted", loc.line_number, name, value);
    }

    refused("", "x");
    refused("a b", "x");
    refused("a=b", "x");
    refused("a;b", "x");
    refused("a\r\nSet-Cookie", "x");
    refused("a", "x\r\nSet-Cookie: evil=1");
    refused("a", "x\n");
    refused("a", "x; Domain=evil.com");
    refused("a", "x y");
    refused("a", "\"x\"");
    refused("a", "x,y");
    refused("a", "x\\y");
    refused("a", "x\0y");
    refused("a", "é");
    refused("a", "x", .{ path = "relative" });
    refused("a", "x", .{ path = "/;Domain=evil.com" });
    refused("a", "x", .{ path = "/\r\n" });
    refused("a", "x", .{ domain = "a.com; Secure" });
    refused("a", "x", .{ domain = "a.com\r\n" });
    refused("a", "x", .{ same_site = .NONE, secure = false });
    refused("__Secure-a", "x", .{ secure = false });
    refused("__Host-a", "x", .{ domain = "example.com" });
    refused("__Host-a", "x", .{ path = "/app" });
    refused("__host-a", "x", .{ secure = false });

    long := alloc_string(4096);

    defer free(long.data);

    for *long it.* = #char "a";

    refused("a", long);

    response: Response;

    ok := set_cookie(*response, "__Host-id", "a.b-c_d=e/f+g", .{ same_site = .NONE });

    check(ok, "a __Host- cookie that keeps the rules");

    cookie, _ := find_header(response.headers, "Set-Cookie");

    check(cookie == "__Host-id=a.b-c_d=e/f+g; Path=/; HttpOnly; Secure; SameSite=None", "got '%'", cookie);
}

server_side :: (api: *Client) {
    reply := get_path(api, "/login");

    cookies: [..] string;
    cookies.allocator = temp;

    for reply.headers if it.name == "Set-Cookie" array_add(*cookies, it.value);

    check(cookies.count == 2, "two Set-Cookie headers: %", cookies.count);

    if cookies.count == 2 {
        check(cookies[0] == "session=s3cr3t; Path=/; HttpOnly; Secure; SameSite=Lax", "got '%'", cookies[0]);
        check(cookies[1] == "theme=dark; Path=/; Max-Age=3600; Secure; SameSite=Lax", "got '%'", cookies[1]);
    }

    sent := Header_Field.[
        .{ name = "cookie", value = " a=1;b=\"two\"; junk; =x; c=; d=e=f ;a=2" },
        .{ name = "Cookie", value = "z=26" },
    ];

    reply = get_path(api, "/whoami", sent);

    check(reply.body == "[a=1][b=two][c=][d=e=f][a=2][z=26]", "got '%'", reply.body);
}

// ---- The jar on its own

names :: (jar: *Cookie_Jar, url: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for cookies_for(jar, url) {
        if it_index append(*builder, " ");

        append(*builder, it.key);
    }

    return builder_to_string(*builder,, temp);
}

jar_rules :: () {
    jar: Cookie_Jar;

    defer free(*jar);

    // Each case starts from an empty jar.
    accepts :: (jar: *Cookie_Jar, url: string, set: string, loc := #caller_location) {
        free(jar);
        check(store_cookie(jar, url, set), "line %: '%' was refused", loc.line_number, set);
    }

    refuses :: (jar: *Cookie_Jar, url: string, set: string, loc := #caller_location) {
        free(jar);
        ok := store_cookie(jar, url, set);
        check(!ok && jar.cookies.count == 0, "line %: '%' was stored", loc.line_number, set);
    }

    site := "https://www.example.com/a/b";

    refuses(*jar, site, "novalue");
    refuses(*jar, site, "=x");
    refuses(*jar, site, "");
    refuses(*jar, site, "a=1\r\nb=2");
    refuses(*jar, site, "a=1\0");
    refuses(*jar, site, "a=1; Domain=com");
    refuses(*jar, site, "a=1; Domain=.com");
    refuses(*jar, site, "a=1; Domain=example.com.");
    refuses(*jar, site, "a=1; Domain=ample.com");
    refuses(*jar, site, "a=1; Domain=other.org");
    refuses(*jar, site, "a=1; Domain=api.www.example.com");
    refuses(*jar, "https://127.0.0.1/", "a=1; Domain=0.0.1");
    refuses(*jar, "https://[::1]/", "a=1; Domain=example.com");
    refuses(*jar, "http://www.example.com/", "a=1; Secure");
    refuses(*jar, site, "__Secure-a=1");
    refuses(*jar, site, "__Host-a=1; Secure; Path=/; Domain=example.com");
    refuses(*jar, site, "__Host-a=1; Secure");
    refuses(*jar, "ftp://example.com/", "a=1");

    accepts(*jar, site, "__Host-a=1; Secure; Path=/");

    // Host-only unless `Domain` says otherwise.
    accepts(*jar, site, "a=1; Path=/");
    check(names(*jar, "https://www.example.com/") == "a", "the host that set it");
    check(names(*jar, "https://WWW.Example.COM/") == "a", "host names have no case");
    check(names(*jar, "https://example.com/") == "", "not its parent");
    check(names(*jar, "https://x.www.example.com/") == "", "not its subdomains");
    check(names(*jar, "https://www.example.com.evil.org/") == "", "not a look-alike");

    accepts(*jar, site, "a=1; Domain=.Example.com; Path=/");
    check(names(*jar, "https://example.com/") == "a", "the domain");
    check(names(*jar, "https://deep.api.example.com/") == "a", "its subdomains");
    check(names(*jar, "https://badexample.com/") == "", "only at a label boundary");

    accepts(*jar, "https://localhost/", "a=1; Domain=localhost");
    check(names(*jar, "https://x.localhost/") == "", "one label is host-only");

    // Paths.
    accepts(*jar, site, "a=1");
    check(names(*jar, "https://www.example.com/a") == "a", "the default path is the folder");
    check(names(*jar, "https://www.example.com/a/c?x=1") == "a", "below it");
    check(names(*jar, "https://www.example.com/ab") == "", "not a longer name");
    check(names(*jar, "https://www.example.com/") == "", "not above it");

    // Secure.
    accepts(*jar, site, "a=1; Secure; Path=/");
    check(names(*jar, "http://www.example.com/") == "", "Secure stays off plain HTTP");
    check(!store_cookie(*jar, "http://www.example.com/", "a=evil; Path=/"), "plain HTTP cannot replace it");
    check(!store_cookie(*jar, "http://example.com/", "a=evil; Domain=example.com; Path=/x"), "or shadow it");
    check(cookies_for(*jar, site)[0].value == "1", "it kept its value");

    accepts(*jar, "http://localhost:8080/", "a=1; Secure");
    check(names(*jar, "http://localhost:9090/") == "a", "loopback counts as secure; ports are not a boundary");

    // Expiry.
    accepts(*jar, site, "a=1; Path=/");

    check(store_cookie(*jar, site, "a=; Path=/; Max-Age=0") && names(*jar, site) == "", "Max-Age=0 removes");
    check(store_cookie(*jar, site, "b=1; Max-Age=-5") && names(*jar, site) == "", "a negative Max-Age");
    check(store_cookie(*jar, site, "c=1; Expires=Sun, 06 Nov 1994 08:49:37 GMT") && names(*jar, site) == "", "a past date");
    check(store_cookie(*jar, site, "d=1; Expires=Sunday, 06-Nov-94 08:49:37 GMT") && names(*jar, site) == "", "the old form");
    check(store_cookie(*jar, site, "e=1; Expires=Wed, 09 Jun 2100 10:18:14 GMT") && names(*jar, site) == "e", "a future date");
    check(store_cookie(*jar, site, "f=1; Expires=Sun, 06 Nov 1994 08:49:37 GMT; Max-Age=100") && names(*jar, site) == "e f", "Max-Age wins: %", names(*jar, site));
    check(store_cookie(*jar, site, "g=1; Expires=soon") && names(*jar, site) == "e f g", "an unreadable date is ignored");
    check(store_cookie(*jar, site, "h=1; Max-Age=99999999999999999999999999") && names(*jar, site) == "e f g h", "a huge age is capped");

    // Longest path first; a replaced cookie keeps its age.
    free(*jar);

    check(store_cookie(*jar, site, "one=1; Path=/") && store_cookie(*jar, site, "two=2; Path=/a") && store_cookie(*jar, site, "three=3; Path=/"), "three cookies");
    check(store_cookie(*jar, site, "one=new; Path=/"), "replacing");
    check(names(*jar, "https://www.example.com/a/x") == "two one three", "order: %", names(*jar, "https://www.example.com/a/x"));

    // One domain cannot fill the jar.
    free(*jar);

    for 1..80 {
        stored := store_cookie(*jar, site, tprint("k%=v; Path=/", it));
        check(stored, "cookie %", it);
    }

    check(cookies_for(*jar, site).count == 50, "at most 50 a domain: %", cookies_for(*jar, site).count);
    check(cookies_for(*jar, site)[0].key == "k31", "the oldest went first");
}

// ---- The client with a jar

jar_in_client :: (api: *Client) {
    jar: Cookie_Jar;

    defer free(*jar);

    reply := get_path(api, "/whoami");

    check(reply.body == "", "no jar, no cookies");

    get_path(api, "/login");
    reply = get_path(api, "/whoami");
    check(reply.body == "", "without a jar Set-Cookie is ignored: '%'", reply.body);

    api.cookie_jar = *jar;
    defer api.cookie_jar = null;

    get_path(api, "/login");
    reply = get_path(api, "/whoami");
    check(reply.body == "[session=s3cr3t][theme=dark]", "the jar sends them back: '%'", reply.body);

    own := Header_Field.[.{ name = "Cookie", value = "mine=1" }];

    reply = get_path(api, "/whoami", own);
    check(reply.body == "[mine=1]", "a request's own Cookie header wins: '%'", reply.body);

    get_path(api, "/logout");
    reply = get_path(api, "/whoami");
    check(reply.body == "[theme=dark]", "removed: '%'", reply.body);

    // A redirect's cookie is stored and sent on the next hop.
    free(*jar);

    response, error := send(api, .{ url = "/away", max_redirects = 3 });

    check(error.kind == .NONE, "the redirect: %", error_text(error));

    followed := into_reply(*response);

    check(followed.body == "[seen=1]", "after a redirect: '%'", followed.body);
}

// The same over TLS, where the server answers with HTTP/2.
over_tls :: (base: string, server: *Server) {
    for http2: bool.[true, false] {
        config: Tls.Tls_Config;

        config.roots_pem = load("ca.pem");
        config.alpn = string.["h2", "http/1.1"];

        check(Tls.tls_config_init(*config).kind == .NONE, "client config");

        defer release_tls_config(*config);

        jar: Cookie_Jar;

        defer free(*jar);

        api: Client;

        api.base_url = base;
        api.tls = *config;
        api.cookie_jar = *jar;
        api.http2 = http2;

        reply := get_path(*api, "/login");

        count := 0;

        for reply.headers if equal_nocase(it.name, "Set-Cookie") count += 1;

        check(reply.http2 == http2, "the protocol (http2 = %)", http2);
        check(count == 2, "both Set-Cookie headers arrived (http2 = %): %", http2, count);

        reply = get_path(*api, "/whoami");

        check(reply.body == "[session=s3cr3t][theme=dark]", "sent back (http2 = %): '%'", http2, reply.body);

        close_idle_connections();
    }
}

app: App;

main :: () {
    if !supported() return;

    get(*app, "/login", login);
    get(*app, "/logout", logout);
    get(*app, "/whoami", whoami);
    get(*app, "/away", away);

    refusals();
    jar_rules();

    run_app(*app, server_side);
    run_app(*app, jar_in_client);

    tls: Tls.Tls_Config;

    tls.certificate_chain_pem = load("server.pem");
    tls.private_key_pem = load("server.key");
    tls.alpn = string.["h2", "http/1.1"];

    check(Tls.tls_config_init(*tls).kind == .NONE, "server config");

    app.config.tls = *tls;
    defer app.config.tls = null;

    run_server(*app, over_tls);

    finish();
}

//= exit 0
